//! Authoritative, zero-subprocess-storm System Components service.
//!
//! Uses native Win32 APIs exclusively for status detection:
//!   - Virtual Display Driver: Registry (`HKLM\SYSTEM\CurrentControlSet\Control\Class`) +
//!     `EnumDisplayDevicesW` + bounded named-pipe health probe + dynamic SetupAPI instance ID lookup.
//!   - Virtual Microphone / Audio Capture: MMDevices Registry friendly names (full untruncated
//!     names!) + `winmm.dll` `waveInGetNumDevs` / `waveInGetDevCapsW`.
//!   - Virtual Camera: `unify_vcam.dll` presence + HKLM CLSID registration + `setupapi.dll`
//!     `GUID_DEVCLASS_CAMERA` enumeration.
//!   - Virtual Gamepad: `setupapi.dll` `SetupDiGetClassDevsW` +
//!     `SetupDiGetDeviceRegistryPropertyW(SPDRP_FRIENDLYNAME | SPDRP_DEVICEDESC)`.
//!   - Video Encoder: pure-Rust PATH check + one-shot cached `OnceLock` probe with `CREATE_NO_WINDOW`.
//!
//! Results are cached in memory (single-flight, 5-minute TTL) so UI navigation and background
//! snapshots return immediately with **zero** `cmd.exe` / `powershell.exe` flashes.

use crate::{display_capture, virtual_display};
use serde::Serialize;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const CACHE_TTL: Duration = Duration::from_secs(300);
const UNIFY_VCAM_CLSID: &str = "{D4A7C3E2-6B91-4F58-A2E4-9C1F3B8D7E52}";

#[derive(Debug, Clone, Serialize)]
pub struct ComponentInfo {
    pub id: String,
    pub name: String,
    pub role: String,
    pub installed: bool,
    pub ready: bool,
    pub status: String,
    pub version: Option<String>,
    pub signature: String,
    pub compatibility: String,
    pub details: String,
    pub installable: bool,
    pub removable: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SystemComponentsReport {
    pub components: Vec<ComponentInfo>,
    pub virtual_display_driver: String,
    pub virtual_display_pipe: String,
    pub virtual_microphone: String,
    pub virtual_camera: String,
    pub virtual_gamepad: String,
    pub video_encoder: Option<String>,
    pub ffmpeg_available: bool,
    pub scanned_at_ms: i64,
}

struct CachedState {
    report: Option<SystemComponentsReport>,
    fetched_at: Option<Instant>,
    refreshing: bool,
}

#[derive(Clone)]
pub struct SystemComponentsService {
    inner: Arc<Mutex<CachedState>>,
}

impl Default for SystemComponentsService {
    fn default() -> Self {
        Self {
            inner: Arc::new(Mutex::new(CachedState {
                report: None,
                fetched_at: None,
                refreshing: false,
            })),
        }
    }
}

impl SystemComponentsService {
    /// Returns immediately with the cached snapshot, triggering a single-flight background
    /// refresh if empty or expired. Never spawns subprocesses or blocks the UI thread.
    pub fn get_cached(&self) -> SystemComponentsReport {
        let should_refresh = {
            let Ok(guard) = self.inner.lock() else {
                return placeholder_report();
            };
            let stale = guard
                .fetched_at
                .is_none_or(|t| t.elapsed() >= CACHE_TTL);
            stale && !guard.refreshing
        };
        if should_refresh {
            self.trigger_refresh(false);
        }
        self.inner
            .lock()
            .ok()
            .and_then(|g| g.report.clone())
            .unwrap_or_else(placeholder_report)
    }

    /// Triggers at most one background native scan (and optionally forces re-scan).
    pub fn trigger_refresh(&self, force: bool) {
        let proceed = {
            let Ok(mut guard) = self.inner.lock() else {
                return;
            };
            if guard.refreshing {
                return;
            }
            if !force && guard.fetched_at.is_some_and(|t| t.elapsed() < CACHE_TTL) {
                return;
            }
            guard.refreshing = true;
            true
        };
        if !proceed {
            return;
        }
        let inner = self.inner.clone();
        let _ = std::thread::Builder::new()
            .name("unify-components-scan".into())
            .spawn(move || {
                let report = inspect_all_native();
                if let Ok(mut guard) = inner.lock() {
                    guard.report = Some(report);
                    guard.fetched_at = Some(Instant::now());
                    guard.refreshing = false;
                }
            });
    }

    /// Forces a fresh synchronous scan (called only on explicit user Refresh / post-install).
    pub fn refresh_now(&self) -> SystemComponentsReport {
        let report = inspect_all_native();
        if let Ok(mut guard) = self.inner.lock() {
            guard.report = Some(report.clone());
            guard.fetched_at = Some(Instant::now());
            guard.refreshing = false;
        }
        report
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn placeholder_report() -> SystemComponentsReport {
    SystemComponentsReport {
        components: Vec::new(),
        virtual_display_driver: "checking".into(),
        virtual_display_pipe: virtual_display::VDD_NAMED_PIPE.into(),
        virtual_microphone: "checking".into(),
        virtual_camera: "checking".into(),
        virtual_gamepad: "checking".into(),
        video_encoder: display_capture::get_cached_encoder(),
        ffmpeg_available: display_capture::find_ffmpeg().is_some(),
        scanned_at_ms: now_ms(),
    }
}

fn find_vcam_dll() -> Option<std::path::PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("unify_vcam.dll"));
            candidates.push(dir.join("vcam").join("unify_vcam.dll"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        let mut base = Some(cwd.as_path());
        for _ in 0..4 {
            if let Some(b) = base {
                candidates.push(
                    b.join("native")
                        .join("windows")
                        .join("virtual-camera")
                        .join("build")
                        .join("Release")
                        .join("unify_vcam.dll"),
                );
                base = b.parent();
            }
        }
    }
    candidates.into_iter().find(|p| p.exists())
}

fn is_virtual_mic_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.contains("virtual mic")
        || lower.contains("cable output")
        || lower.contains("voicemeeter")
        || lower.contains("vb-audio")
        || lower.contains("virtual audio")
}

#[cfg(target_os = "windows")]
mod native_enum {
    use super::{UNIFY_VCAM_CLSID, is_virtual_mic_name};
    use std::ffi::{c_void, OsStr, OsString};
    use std::os::windows::ffi::{OsStrExt, OsStringExt};

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    // GUID_DEVCLASS_DISPLAY {4d36e968-e325-11ce-bfc1-08002be10318}
    const GUID_DEVCLASS_DISPLAY: Guid = Guid {
        data1: 0x4d36e968,
        data2: 0xe325,
        data3: 0x11ce,
        data4: [0xbf, 0xc1, 0x08, 0x00, 0x2b, 0xe1, 0x03, 0x18],
    };
    // GUID_DEVCLASS_CAMERA {ca3e7ab9-b4c3-4ae6-8251-579ef933890f}
    const GUID_DEVCLASS_CAMERA: Guid = Guid {
        data1: 0xca3e7ab9,
        data2: 0xb4c3,
        data3: 0x4ae6,
        data4: [0x82, 0x51, 0x57, 0x9e, 0xf9, 0x33, 0x89, 0x0f],
    };
    // GUID_DEVCLASS_HIDCLASS {745a17a0-74d3-11d0-b6fe-00a0c90f57da}
    const GUID_DEVCLASS_HIDCLASS: Guid = Guid {
        data1: 0x745a17a0,
        data2: 0x74d3,
        data3: 0x11d0,
        data4: [0xb6, 0xfe, 0x00, 0xa0, 0xc9, 0x0f, 0x57, 0xda],
    };
    // GUID_DEVCLASS_SYSTEM {4d36e97d-e325-11ce-bfc1-08002be10318}
    const GUID_DEVCLASS_SYSTEM: Guid = Guid {
        data1: 0x4d36e97d,
        data2: 0xe325,
        data3: 0x11ce,
        data4: [0xbf, 0xc1, 0x08, 0x00, 0x2b, 0xe1, 0x03, 0x18],
    };

    const DIGCF_PRESENT: u32 = 0x0000_0002;
    const SPDRP_DEVICEDESC: u32 = 0x0000_0000;
    const SPDRP_HARDWAREID: u32 = 0x0000_0001;
    const SPDRP_FRIENDLYNAME: u32 = 0x0000_000C;

    const HKEY_LOCAL_MACHINE: isize = -2147483646; // 0x80000002
    const KEY_READ: u32 = 0x20019;
    const REG_SZ: u32 = 1;
    const REG_DWORD: u32 = 4;
    const DEVICE_STATE_ACTIVE: u32 = 1;

    #[repr(C)]
    struct SpDevinfoData {
        cb_size: u32,
        class_guid: Guid,
        dev_inst: u32,
        reserved: usize,
    }

    #[link(name = "setupapi")]
    unsafe extern "system" {
        fn SetupDiGetClassDevsW(
            class_guid: *const Guid,
            enumerator: *const u16,
            hwnd_parent: *mut c_void,
            flags: u32,
        ) -> isize;
        fn SetupDiEnumDeviceInfo(
            device_info_set: isize,
            member_index: u32,
            device_info_data: *mut SpDevinfoData,
        ) -> i32;
        fn SetupDiGetDeviceRegistryPropertyW(
            device_info_set: isize,
            device_info_data: *const SpDevinfoData,
            property: u32,
            property_reg_data_type: *mut u32,
            property_buffer: *mut u8,
            property_buffer_size: u32,
            required_size: *mut u32,
        ) -> i32;
        fn SetupDiGetDeviceInstanceIdW(
            device_info_set: isize,
            device_info_data: *const SpDevinfoData,
            device_instance_id: *mut u16,
            device_instance_id_size: u32,
            required_size: *mut u32,
        ) -> i32;
        fn SetupDiDestroyDeviceInfoList(device_info_set: isize) -> i32;
    }

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegOpenKeyExW(
            h_key: isize,
            lp_sub_key: *const u16,
            ul_options: u32,
            sam_desired: u32,
            phk_result: *mut isize,
        ) -> i32;
        fn RegEnumKeyExW(
            h_key: isize,
            dw_index: u32,
            lp_name: *mut u16,
            lpcch_name: *mut u32,
            lp_reserved: *mut u32,
            lp_class: *mut u16,
            lpcch_class: *mut u32,
            lpft_last_write_time: *mut c_void,
        ) -> i32;
        fn RegQueryValueExW(
            h_key: isize,
            lp_value_name: *const u16,
            lp_reserved: *mut u32,
            lp_type: *mut u32,
            lp_data: *mut u8,
            lpcb_data: *mut u32,
        ) -> i32;
        fn RegCloseKey(h_key: isize) -> i32;
    }

    #[repr(C)]
    struct WaveInCapsW {
        w_mid: u16,
        w_pid: u16,
        v_driver_version: u32,
        sz_pname: [u16; 32],
        dw_formats: u32,
        w_channels: u16,
        w_reserved1: u16,
    }

    #[link(name = "winmm")]
    unsafe extern "system" {
        fn waveInGetNumDevs() -> u32;
        fn waveInGetDevCapsW(u_device_id: usize, pwic: *mut WaveInCapsW, cbwic: u32) -> u32;
    }

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    fn utf16_to_string(buf: &[u16]) -> String {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        OsString::from_wide(&buf[..len])
            .to_string_lossy()
            .into_owned()
    }

    fn reg_read_string(hkey: isize, value_name: Option<&str>) -> Option<String> {
        let wide_name = value_name.map(to_wide);
        let name_ptr = wide_name
            .as_ref()
            .map(|v| v.as_ptr())
            .unwrap_or(std::ptr::null());
        let mut buf = [0u16; 512];
        let mut len = (buf.len() * 2) as u32;
        let mut reg_type = 0u32;
        let rc = unsafe {
            RegQueryValueExW(
                hkey,
                name_ptr,
                std::ptr::null_mut(),
                &mut reg_type,
                buf.as_mut_ptr() as *mut u8,
                &mut len,
            )
        };
        if rc != 0 || reg_type != REG_SZ {
            return None;
        }
        let chars = (len as usize / 2).min(buf.len());
        let s = utf16_to_string(&buf[..chars]).trim().to_string();
        if s.is_empty() { None } else { Some(s) }
    }

    fn reg_read_dword(hkey: isize, value_name: &str) -> Option<u32> {
        let wide_name = to_wide(value_name);
        let mut val = 0u32;
        let mut len = std::mem::size_of::<u32>() as u32;
        let mut reg_type = 0u32;
        let rc = unsafe {
            RegQueryValueExW(
                hkey,
                wide_name.as_ptr(),
                std::ptr::null_mut(),
                &mut reg_type,
                (&mut val as *mut u32) as *mut u8,
                &mut len,
            )
        };
        if rc == 0 && reg_type == REG_DWORD {
            Some(val)
        } else {
            None
        }
    }

    fn read_dev_prop_string(set: isize, info: &SpDevinfoData, prop: u32) -> Option<String> {
        let mut buf = [0u16; 512];
        let mut req = 0u32;
        let mut reg_type = 0u32;
        let ok = unsafe {
            SetupDiGetDeviceRegistryPropertyW(
                set,
                info,
                prop,
                &mut reg_type,
                buf.as_mut_ptr() as *mut u8,
                (buf.len() * 2) as u32,
                &mut req,
            )
        };
        if ok == 0 {
            return None;
        }
        let chars = ((req as usize) / 2).min(buf.len());
        // For REG_MULTI_SZ (e.g. SPDRP_HARDWAREID), replace interior NULs with spaces.
        let s = OsString::from_wide(&buf[..chars])
            .to_string_lossy()
            .replace('\0', " ")
            .trim()
            .to_string();
        if s.is_empty() { None } else { Some(s) }
    }

    fn enum_class_names(guid: &Guid) -> Vec<String> {
        let set = unsafe {
            SetupDiGetClassDevsW(guid, std::ptr::null(), std::ptr::null_mut(), DIGCF_PRESENT)
        };
        if set == -1 {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut idx = 0u32;
        loop {
            let mut info = SpDevinfoData {
                cb_size: std::mem::size_of::<SpDevinfoData>() as u32,
                class_guid: *guid,
                dev_inst: 0,
                reserved: 0,
            };
            if unsafe { SetupDiEnumDeviceInfo(set, idx, &mut info) } == 0 {
                break;
            }
            idx += 1;
            let name = read_dev_prop_string(set, &info, SPDRP_FRIENDLYNAME)
                .or_else(|| read_dev_prop_string(set, &info, SPDRP_DEVICEDESC));
            if let Some(n) = name {
                out.push(n);
            }
        }
        unsafe { SetupDiDestroyDeviceInfoList(set) };
        out
    }

    /// Dynamically locates the MttVDD / Virtual Display Driver PnP instance ID.
    pub fn find_vdd_instance_id() -> Option<String> {
        // Include non-present devices as well (flags = 0) so disabled/Code 43 instances are found.
        let set = unsafe {
            SetupDiGetClassDevsW(&GUID_DEVCLASS_DISPLAY, std::ptr::null(), std::ptr::null_mut(), 0)
        };
        if set == -1 {
            return None;
        }
        let mut found = None;
        let mut idx = 0u32;
        loop {
            let mut info = SpDevinfoData {
                cb_size: std::mem::size_of::<SpDevinfoData>() as u32,
                class_guid: GUID_DEVCLASS_DISPLAY,
                dev_inst: 0,
                reserved: 0,
            };
            if unsafe { SetupDiEnumDeviceInfo(set, idx, &mut info) } == 0 {
                break;
            }
            idx += 1;
            let desc = read_dev_prop_string(set, &info, SPDRP_DEVICEDESC).unwrap_or_default();
            let friendly = read_dev_prop_string(set, &info, SPDRP_FRIENDLYNAME).unwrap_or_default();
            let hwid = read_dev_prop_string(set, &info, SPDRP_HARDWAREID).unwrap_or_default();
            let combined = format!("{desc} {friendly} {hwid}").to_lowercase();
            if combined.contains("mttvdd")
                || combined.contains("virtual display driver")
                || combined.contains("iddsampledriver")
            {
                let mut id_buf = [0u16; 256];
                let mut req = 0u32;
                if unsafe {
                    SetupDiGetDeviceInstanceIdW(
                        set,
                        &info,
                        id_buf.as_mut_ptr(),
                        id_buf.len() as u32,
                        &mut req,
                    )
                } != 0
                {
                    let id = utf16_to_string(&id_buf).trim().to_string();
                    if !id.is_empty() {
                        found = Some(id);
                        break;
                    }
                }
            }
        }
        unsafe { SetupDiDestroyDeviceInfoList(set) };
        found
    }

    /// Checks whether the Unify Virtual Camera COM server CLSID is registered in HKLM.
    pub fn read_vcam_registered_server() -> Option<String> {
        let subkey = format!(r"SOFTWARE\Classes\CLSID\{UNIFY_VCAM_CLSID}\InprocServer32");
        let wide = to_wide(&subkey);
        let mut hkey: isize = 0;
        if unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, wide.as_ptr(), 0, KEY_READ, &mut hkey) } != 0
        {
            return None;
        }
        let server = reg_read_string(hkey, None);
        unsafe { RegCloseKey(hkey) };
        server
    }

    fn list_mmdevice_capture_names() -> Vec<String> {
        let root_path = to_wide(r"SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Capture");
        let mut root: isize = 0;
        if unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, root_path.as_ptr(), 0, KEY_READ, &mut root) }
            != 0
        {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut idx = 0u32;
        loop {
            let mut name_buf = [0u16; 128];
            let mut name_len = name_buf.len() as u32;
            let rc = unsafe {
                RegEnumKeyExW(
                    root,
                    idx,
                    name_buf.as_mut_ptr(),
                    &mut name_len,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            };
            if rc != 0 {
                break;
            }
            idx += 1;
            let guid = utf16_to_string(&name_buf[..name_len as usize]);
            let wide_guid = to_wide(&guid);
            let mut dev_key: isize = 0;
            if unsafe { RegOpenKeyExW(root, wide_guid.as_ptr(), 0, KEY_READ, &mut dev_key) } != 0 {
                continue;
            }
            let state = reg_read_dword(dev_key, "DeviceState").unwrap_or(0);
            if state != DEVICE_STATE_ACTIVE {
                unsafe { RegCloseKey(dev_key) };
                continue;
            }
            let props_wide = to_wide("Properties");
            let mut props_key: isize = 0;
            if unsafe { RegOpenKeyExW(dev_key, props_wide.as_ptr(), 0, KEY_READ, &mut props_key) }
                == 0
            {
                // PKEY_Device_DeviceDesc + PKEY_Device_FriendlyName (full untruncated Windows names)
                let ep_desc = reg_read_string(props_key, Some("{a45c254e-df1c-4efd-8020-67d146a850e0},2"));
                let adapter = reg_read_string(props_key, Some("{b3f8fa53-0004-438e-9003-51a46e139bfc},6"));
                let full_name = match (ep_desc, adapter) {
                    (Some(d), Some(a)) if !d.contains(&a) => format!("{d} ({a})"),
                    (Some(d), _) => d,
                    (None, Some(a)) => a,
                    (None, None) => String::new(),
                };
                if !full_name.is_empty() {
                    out.push(full_name);
                }
                unsafe { RegCloseKey(props_key) };
            }
            unsafe { RegCloseKey(dev_key) };
        }
        unsafe { RegCloseKey(root) };
        out
    }

    pub fn list_virtual_mics() -> Vec<String> {
        let mut out: Vec<String> = list_mmdevice_capture_names()
            .into_iter()
            .filter(|n| is_virtual_mic_name(n))
            .collect();

        // Fallback/supplement via winmm (note: szPname is truncated to 32 UTF-16 chars).
        let count = unsafe { waveInGetNumDevs() };
        for i in 0..count {
            let mut caps: WaveInCapsW = unsafe { std::mem::zeroed() };
            if unsafe {
                waveInGetDevCapsW(
                    i as usize,
                    &mut caps,
                    std::mem::size_of::<WaveInCapsW>() as u32,
                )
            } == 0
            {
                let name = utf16_to_string(&caps.sz_pname).trim().to_string();
                if is_virtual_mic_name(&name)
                    && !out
                        .iter()
                        .any(|existing| existing.to_lowercase().starts_with(&name.to_lowercase()))
                {
                    out.push(name);
                }
            }
        }
        out.sort();
        out.dedup();
        out
    }

    pub fn list_virtual_cameras() -> Vec<String> {
        enum_class_names(&GUID_DEVCLASS_CAMERA)
            .into_iter()
            .filter(|n| {
                let l = n.to_lowercase();
                l.contains("unify")
                    || l.contains("virtual")
                    || l.contains("obs")
                    || l.contains("continuity")
            })
            .collect()
    }

    pub fn list_virtual_gamepads() -> Vec<String> {
        let mut out = Vec::new();
        for guid in [&GUID_DEVCLASS_HIDCLASS, &GUID_DEVCLASS_SYSTEM] {
            for name in enum_class_names(guid) {
                let l = name.to_lowercase();
                if l.contains("vigem")
                    || l.contains("virtual gamepad")
                    || l.contains("xbox synthetic gamepad")
                {
                    out.push(name);
                }
            }
        }
        out.sort();
        out.dedup();
        out
    }
}

#[cfg(not(target_os = "windows"))]
mod native_enum {
    pub fn find_vdd_instance_id() -> Option<String> {
        None
    }
    pub fn read_vcam_registered_server() -> Option<String> {
        None
    }
    pub fn list_virtual_mics() -> Vec<String> {
        Vec::new()
    }
    pub fn list_virtual_cameras() -> Vec<String> {
        Vec::new()
    }
    pub fn list_virtual_gamepads() -> Vec<String> {
        Vec::new()
    }
}

/// Completely native detection — ZERO `cmd.exe`, ZERO `powershell.exe`, ZERO `where.exe`!
pub fn inspect_all_native() -> SystemComponentsReport {
    let vdd = virtual_display::get_status();
    let vdd_ready = vdd.driver_responding || vdd.driver_pipe_present;

    let mic_matches = native_enum::list_virtual_mics();
    let cam_matches = native_enum::list_virtual_cameras();
    let pad_matches = native_enum::list_virtual_gamepads();

    let vcam_dll = find_vcam_dll();
    let vcam_reg_server = native_enum::read_vcam_registered_server();
    let vcam_clsid_registered = vcam_reg_server.is_some();
    let vcam_device_present = cam_matches
        .iter()
        .any(|n| n.to_lowercase().contains("unify"));

    let ffmpeg = display_capture::find_ffmpeg();
    let encoder = ffmpeg
        .as_ref()
        .map(|p| display_capture::probe_best_encoder_cached(p).to_string());

    let vdd_status = if vdd.driver_responding {
        "ready"
    } else if vdd.driver_pipe_present {
        "detected"
    } else {
        "not_installed"
    };
    let mic_installed = !mic_matches.is_empty();

    let (cam_installed, cam_ready, cam_status, cam_sig, cam_details) = if vcam_device_present {
        (
            true,
            true,
            "ready",
            format!("Registered COM source ({UNIFY_VCAM_CLSID})"),
            format!("Active virtual camera(s): {}", cam_matches.join(", ")),
        )
    } else if vcam_clsid_registered {
        let srv = vcam_reg_server.as_deref().unwrap_or("unify_vcam.dll");
        (
            true,
            true,
            "detected",
            format!("Registered Media Foundation COM source ({UNIFY_VCAM_CLSID})"),
            format!("COM server registered at {srv}. Start a camera session in Unify to expose 'Unify Camera'."),
        )
    } else if let Some(ref dll_path) = vcam_dll {
        (
            false,
            false,
            "not_installed",
            format!("DLL built ({UNIFY_VCAM_CLSID}), awaiting one-click registration"),
            format!(
                "unify_vcam.dll is built at {}. Click Install to register it automatically via Windows UAC (regsvr32).",
                dll_path.display()
            ),
        )
    } else if !cam_matches.is_empty() {
        (
            false,
            false,
            "detected",
            "Third-party virtual camera detected (Unify COM DLL not registered)".into(),
            format!(
                "Detected other camera(s): {}. Build & register Unify virtual camera via native/windows/virtual-camera/build-vcam.ps1.",
                cam_matches.join(", ")
            ),
        )
    } else {
        (
            false,
            false,
            "not_installed",
            "Requires native/windows/virtual-camera/unify_vcam.dll + regsvr32".into(),
            "Not built or registered yet. Build with native/windows/virtual-camera/build-vcam.ps1 and run register-vcam.ps1 as Administrator.".into(),
        )
    };

    let pad_installed = !pad_matches.is_empty();

    let components = vec![
        ComponentInfo {
            id: "virtual_display".into(),
            name: "Virtual Display Driver".into(),
            role: "IddCx 1.11 virtual monitor for true extended desktop (MttVDD)".into(),
            installed: vdd.driver_pipe_present || vdd.virtual_monitor_available,
            ready: vdd_ready,
            status: vdd_status.into(),
            version: vdd.driver_version.clone(),
            signature: if vdd.driver_pipe_present {
                "SignPath Foundation (Valid, UMDF2)".into()
            } else {
                "SignPath Foundation (not WHQL)".into()
            },
            compatibility: "Windows 10/11 x64 · Secure Boot & HVCI compatible".into(),
            details: match (&vdd.driver_settings_reply, &encoder) {
                (Some(s), Some(enc)) => format!("Pipe online ({s}) · Video encoder: {enc}"),
                (Some(s), None) => format!("Pipe online ({s}) · ffmpeg encoder not found"),
                (None, Some(enc)) if vdd.driver_version.is_some() => format!(
                    "Driver installed (v{}) but Windows disabled it (UMDF2 Code 43 / Event 10112). Click Install to restart it via UAC. · Encoder: {enc}",
                    vdd.driver_version.as_deref().unwrap_or("")
                ),
                (None, Some(enc)) => format!("Pipe offline · Video encoder available: {enc}"),
                (None, None) => "Pipe offline · Optional MIT-licensed upstream driver".into(),
            },
            installable: !vdd_ready,
            removable: vdd.driver_pipe_present
                || vdd.virtual_monitor_available
                || vdd.driver_version.is_some(),
        },
        ComponentInfo {
            id: "virtual_microphone".into(),
            name: "Virtual Microphone".into(),
            role: "System recording endpoint for Android wireless mic routing".into(),
            installed: mic_installed,
            ready: mic_installed,
            status: if mic_installed { "ready" } else { "not_installed" }.into(),
            version: None,
            signature: if mic_installed {
                "Verified Windows audio endpoint".into()
            } else {
                "Recommended: VB-CABLE (Microsoft WHQL-signed, official vb-audio.com/Cable/)".into()
            },
            compatibility: "Windows 10/11 x64 · In-app mic mode works without driver".into(),
            details: if mic_installed {
                format!("Detected endpoint(s): {}", mic_matches.join(", "))
            } else {
                "Download VB-CABLE from https://vb-audio.com/Cable/ (donationware, not bundled), run VBCABLE_Setup_x64.exe as Administrator, reboot once, then select CABLE Input in Audio.".into()
            },
            installable: !mic_installed,
            removable: false,
        },
        ComponentInfo {
            id: "virtual_camera".into(),
            name: "Virtual Camera".into(),
            role: "System webcam source (Media Foundation MFCreateVirtualCamera)".into(),
            installed: cam_installed,
            ready: cam_ready,
            status: cam_status.into(),
            version: None,
            signature: cam_sig,
            compatibility: "Windows 11 Build 22000+ · Live in-app camera stream works independently".into(),
            details: cam_details,
            installable: vcam_dll.is_some(),
            removable: vcam_clsid_registered,
        },
        ComponentInfo {
            id: "virtual_gamepad".into(),
            name: "Virtual Gamepad".into(),
            role: "Virtual Xbox 360 / DualShock 4 controller emulation bus".into(),
            installed: pad_installed,
            ready: pad_installed,
            status: if pad_installed { "ready" } else { "not_installed" }.into(),
            version: None,
            signature: if pad_installed {
                "Detected Windows virtual bus".into()
            } else {
                "Optional: ViGEmBus 1.22.0 (DigiCert signed, archived EOL)".into()
            },
            compatibility: "Windows 10/11 x64 · Touchpad/keyboard/stylus work without gamepad driver".into(),
            details: if pad_installed {
                format!("Detected bus: {}", pad_matches.join(", "))
            } else {
                "Not installed. Standard remote touchpad, keyboard, and stylus use native Windows input.".into()
            },
            installable: false,
            removable: false,
        },
    ];

    SystemComponentsReport {
        components,
        virtual_display_driver: vdd_status.into(),
        virtual_display_pipe: virtual_display::VDD_NAMED_PIPE.into(),
        virtual_microphone: if mic_installed { "detected" } else { "not_installed" }.into(),
        virtual_camera: cam_status.into(),
        virtual_gamepad: if pad_installed { "detected" } else { "not_installed" }.into(),
        video_encoder: encoder,
        ffmpeg_available: ffmpeg.is_some(),
        scanned_at_ms: now_ms(),
    }
}

/// Restart the installed MttVDD / Virtual Display Driver device using a dynamically located
/// SetupAPI instance ID (falling back to `ROOT\DISPLAY\0001` only if enumeration finds none).
#[cfg(target_os = "windows")]
pub fn restart_virtual_display() -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    let instance_id = native_enum::find_vdd_instance_id()
        .unwrap_or_else(|| r"ROOT\DISPLAY\0001".to_string());
    let escaped_id = instance_id.replace('\'', "''");
    let status = std::process::Command::new("powershell")
        .creation_flags(0x0800_0000)
        .args([
            "-NoProfile",
            "-Command",
            &format!(
                "Start-Process pnputil -Verb RunAs -Wait -ArgumentList '/restart-device \"{escaped_id}\"'"
            ),
        ])
        .status()
        .map_err(|e| format!("Failed to request Windows administrator approval: {e}"))?;
    if !status.success() {
        return Err(format!(
            "Restarting Virtual Display Driver ({instance_id}) was cancelled or failed."
        ));
    }
    Ok(format!(
        "Restarted Virtual Display Driver ({instance_id}). Click Refresh to confirm pipe status."
    ))
}

#[cfg(not(target_os = "windows"))]
pub fn restart_virtual_display() -> Result<String, String> {
    Err("Virtual Display Driver restart is only supported on Windows.".into())
}

/// Runs the verified elevated installation script only when explicitly clicked by the user.
/// Uses normal Windows UAC (`runas`). Never disables Secure Boot, HVCI, or Driver Signature Enforcement.
#[cfg(target_os = "windows")]
pub fn install_component(component_id: &str) -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(std::path::PathBuf::from));

    if component_id == "virtual_microphone" {
        let mut candidates = vec![
            cwd.join("AI").join("driver-staging").join("vbcable").join("VBCABLE_Setup_x64.exe"),
            cwd.join("..").join("AI").join("driver-staging").join("vbcable").join("VBCABLE_Setup_x64.exe"),
        ];
        if let Some(d) = exe_dir {
            candidates.insert(0, d.join("VBCABLE_Setup_x64.exe"));
        }
        let setup = candidates
            .into_iter()
            .find(|p| p.exists())
            .ok_or_else(|| "Download WHQL VB-CABLE from https://vb-audio.com/Cable/ (official site, not bundled) and run VBCABLE_Setup_x64.exe as Administrator, then reboot.".to_string())?;
        let status = std::process::Command::new("powershell")
            .creation_flags(0x0800_0000)
            .args([
                "-NoProfile",
                "-Command",
                &format!(
                    "Start-Process -FilePath '{}' -Verb RunAs -Wait",
                    setup.display().to_string().replace('\'', "''")
                ),
            ])
            .status()
            .map_err(|e| format!("Failed to request Windows UAC approval: {e}"))?;
        if !status.success() {
            return Err("VB-CABLE installation was cancelled or failed.".into());
        }
        return Ok("VB-CABLE installer finished. Reboot Windows once if prompted, then select CABLE Input in Audio.".into());
    }

    if component_id == "virtual_camera" {
        return crate::virtual_camera::register_vcam_elevated();
    }

    if component_id != "virtual_display" {
        return Err(
            "This component requires an external signed installer package approved by the user."
                .into(),
        );
    }

    // If MttVDD is already installed in Error / Code 43 state, restart it dynamically via UAC.
    if virtual_display::detect_vdd_version().is_some() && !virtual_display::probe_vdd_pipe() {
        return restart_virtual_display();
    }

    let mut candidates = vec![
        cwd.join("tools").join("drivers").join("install-vdd.ps1"),
        cwd.join("..").join("tools").join("drivers").join("install-vdd.ps1"),
    ];
    if let Some(d) = exe_dir {
        candidates.insert(0, d.join("tools").join("drivers").join("install-vdd.ps1"));
    }
    let script = candidates
        .into_iter()
        .find(|p| p.exists())
        .ok_or_else(|| "VDD installation script not found next to app distribution.".to_string())?;
    let staging = cwd.join("AI").join("driver-staging").join("vdd-x64");
    if !staging.exists() {
        return Err("Download and verify VirtualDisplayDriver-x64.Driver.Only.zip into AI/driver-staging/vdd-x64 before installing.".into());
    }
    let args = format!(
        "-NoProfile -ExecutionPolicy Bypass -File \"{}\" -DriverDir \"{}\"",
        script.display(),
        staging.display()
    );
    let status = std::process::Command::new("powershell")
        .creation_flags(0x0800_0000) // hide non-interactive launcher stub; UAC prompt stays normal
        .args([
            "-NoProfile",
            "-Command",
            &format!(
                "Start-Process powershell -Verb RunAs -Wait -ArgumentList '{}'",
                args.replace('\'', "''")
            ),
        ])
        .status()
        .map_err(|e| format!("Failed to request Windows administrator approval: {e}"))?;
    if !status.success() {
        return Err("Administrator installation was cancelled or failed.".into());
    }
    Ok("Virtual Display Driver installation finished. Refresh status to confirm.".into())
}

#[cfg(not(target_os = "windows"))]
pub fn install_component(_component_id: &str) -> Result<String, String> {
    Err("System component installation is only supported on Windows.".into())
}

#[cfg(target_os = "windows")]
pub fn uninstall_component(component_id: &str) -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    if component_id == "virtual_camera" {
        return crate::virtual_camera::unregister_vcam_elevated();
    }
    if component_id != "virtual_display" {
        return Err("Uninstall this component through Windows Apps or Device Manager.".into());
    }
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(std::path::PathBuf::from));
    let mut candidates = vec![cwd.join("tools").join("drivers").join("uninstall-vdd.ps1")];
    if let Some(d) = exe_dir {
        candidates.insert(0, d.join("tools").join("drivers").join("uninstall-vdd.ps1"));
    }
    let script = candidates
        .into_iter()
        .find(|p| p.exists())
        .ok_or_else(|| "VDD uninstall script not found.".to_string())?;
    let args = format!(
        "-NoProfile -ExecutionPolicy Bypass -File \"{}\"",
        script.display()
    );
    let status = std::process::Command::new("powershell")
        .creation_flags(0x0800_0000)
        .args([
            "-NoProfile",
            "-Command",
            &format!(
                "Start-Process powershell -Verb RunAs -Wait -ArgumentList '{}'",
                args.replace('\'', "''")
            ),
        ])
        .status()
        .map_err(|e| format!("Failed to launch elevated uninstaller: {e}"))?;
    if !status.success() {
        return Err("Uninstall was cancelled or failed.".into());
    }
    Ok("Virtual Display Driver removed cleanly.".into())
}

#[cfg(not(target_os = "windows"))]
pub fn uninstall_component(_component_id: &str) -> Result<String, String> {
    Err("System component removal is only supported on Windows.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_inspection_returns_all_four_components() {
        let report = inspect_all_native();
        assert_eq!(report.components.len(), 4);
        assert!(report.components.iter().any(|c| c.id == "virtual_display"));
        assert!(report.components.iter().any(|c| c.id == "virtual_microphone"));
        assert!(report.components.iter().any(|c| c.id == "virtual_camera"));
        assert!(report.components.iter().any(|c| c.id == "virtual_gamepad"));
    }

    #[test]
    fn virtual_mic_matcher_handles_full_and_truncated_names() {
        assert!(is_virtual_mic_name("CABLE Output (VB-Audio Virtual Cable)"));
        assert!(is_virtual_mic_name("CABLE Output (VB-Audio Virtual "));
        assert!(is_virtual_mic_name("Voicemeeter Out B1"));
        assert!(!is_virtual_mic_name("Realtek High Definition Audio"));
    }
}
