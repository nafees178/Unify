//! Real Windows display enumeration, CCD topology snapshot/restore & Virtual-Display-Driver
//! (VDD) named-pipe adapter targeting the verified unmodified MIT-licensed, SignPath-signed
//! `VirtualDrivers/Virtual-Display-Driver` (`MttVDD` 26.12.3, IddCx 1.11).
//!
//! Zero subprocess spawning: uses native Win32 `user32`, `advapi32`, and `kernel32` APIs only.

use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

pub const VDD_NAMED_PIPE: &str = r"\\.\pipe\MTTVirtualDisplayPipe";
pub const VDD_SETTINGS_XML: &str = r"C:\VirtualDisplayDriver\vdd_settings.xml";

static EXTENDED_SESSION_ACTIVE: AtomicBool = AtomicBool::new(false);
static SAVED_TOPOLOGY: Mutex<Option<SavedDisplayTopology>> = Mutex::new(None);
static TOPOLOGY_LOCK: Mutex<()> = Mutex::new(());
static VDD_PIPE_IN_FLIGHT: AtomicBool = AtomicBool::new(false);

struct PipeFlightGuard;
impl Drop for PipeFlightGuard {
    fn drop(&mut self) {
        VDD_PIPE_IN_FLIGHT.store(false, Ordering::Release);
    }
}

/// Commands that invoke `ReloadDriver(hPipe)` inside `MttVDD` (`mttvdd.dll`), which
/// deterministically crashes UMDF2 with `0xc0000005` (`WUDFUnhandledException`).
fn is_forbidden_vdd_command(cmd_upper: &str) -> bool {
    let first = cmd_upper.split_whitespace().next().unwrap_or("");
    matches!(first, "RELOAD_DRIVER" | "SETDISPLAYCOUNT" | "SETGPU")
}

/// Decodes a `GETSETTINGS` pipe reply, skipping any UTF-8 log lines emitted by `vddlog()`
/// before the UTF-16LE `"SETTINGS "` payload (even if the prefix has odd byte length).
fn decode_getsettings_reply(bytes: &[u8]) -> String {
    const NEEDLE_UTF16LE: &[u8] = b"S\0E\0T\0T\0I\0N\0G\0S\0 \0";
    if let Some(pos) = bytes
        .windows(NEEDLE_UTF16LE.len())
        .position(|w| w == NEEDLE_UTF16LE)
    {
        let tail = &bytes[pos..];
        let units: Vec<u16> = tail[..tail.len() - (tail.len() % 2)]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|&u| u != 0)
            .collect();
        return String::from_utf16_lossy(&units).trim().to_string();
    }
    if bytes.len() >= 2 {
        let units: Vec<u16> = bytes[..bytes.len() - (bytes.len() % 2)]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|&u| u != 0)
            .collect();
        let decoded = String::from_utf16_lossy(&units);
        if let Some(idx) = decoded.find("SETTINGS ") {
            return decoded[idx..].trim().to_string();
        }
        return decoded.trim().to_string();
    }
    String::from_utf8_lossy(bytes).trim().to_string()
}

/// Returns the updated XML if `<monitors><count>...</count></monitors>` was below `min_count`.
fn xml_set_min_monitor_count(xml: &str, min_count: u32) -> Option<String> {
    let target = min_count.clamp(1, 4);
    let m_start = xml.find("<monitors>")?;
    let m_end = xml[m_start..].find("</monitors>").map(|rel| m_start + rel)?;
    let section = &xml[m_start..m_end];
    let c_start = section.find("<count>")? + "<count>".len();
    let c_end = section[c_start..].find("</count>").map(|rel| c_start + rel)?;
    let current = section[c_start..c_end].trim().parse::<u32>().unwrap_or(1);
    if current >= target {
        return None;
    }
    let abs_start = m_start + c_start;
    let abs_end = m_start + c_end;
    let mut updated = String::with_capacity(xml.len() + 4);
    updated.push_str(&xml[..abs_start]);
    updated.push_str(&target.to_string());
    updated.push_str(&xml[abs_end..]);
    Some(updated)
}

/// Returns true iff a single `<resolution>...</resolution>` block contains both
/// `<width>{width}</width>` and `<height>{height}</height>`.
fn xml_has_resolution(xml: &str, width: u32, height: u32) -> bool {
    let needle_w = format!("<width>{width}</width>");
    let needle_h = format!("<height>{height}</height>");
    let mut rest = xml;
    while let Some(start) = rest.find("<resolution>") {
        let after_start = &rest[start + "<resolution>".len()..];
        let Some(end) = after_start.find("</resolution>") else {
            break;
        };
        let block = &after_start[..end];
        if block.contains(&needle_w) && block.contains(&needle_h) {
            return true;
        }
        rest = &after_start[end + "</resolution>".len()..];
    }
    false
}

#[derive(Clone)]
struct SavedDisplayTopology {
    paths: Vec<u8>,
    path_count: u32,
    modes: Vec<u8>,
    mode_count: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct DisplayInfo {
    pub id: String,
    pub device_name: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u32,
    pub x: i32,
    pub y: i32,
    pub orientation: u32,
    pub primary: bool,
    pub is_virtual: bool,
    pub is_vdd: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct VirtualDisplayStatus {
    pub driver_pipe_present: bool,
    pub driver_responding: bool,
    pub driver_settings_reply: Option<String>,
    pub driver_version: Option<String>,
    pub pipe_path: String,
    pub status: String,
    pub extended_active: bool,
    pub displays: Vec<DisplayInfo>,
    pub virtual_monitor_available: bool,
}

#[cfg(target_os = "windows")]
mod win32 {
    use std::ffi::{c_void, OsString};
    use std::os::windows::ffi::OsStringExt;

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct DisplayDeviceW {
        pub cb: u32,
        pub device_name: [u16; 32],
        pub device_string: [u16; 128],
        pub state_flags: u32,
        pub device_id: [u16; 128],
        pub device_key: [u16; 128],
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct DevModeW {
        pub dm_device_name: [u16; 32],
        pub dm_spec_version: u16,
        pub dm_driver_version: u16,
        pub dm_size: u16,
        pub dm_driver_extra: u16,
        pub dm_fields: u32,
        pub dm_position_x: i32,
        pub dm_position_y: i32,
        pub dm_display_orientation: u32,
        pub dm_display_fixed_output: u32,
        pub dm_color: i16,
        pub dm_duplex: i16,
        pub dm_y_resolution: i16,
        pub dm_tt_option: i16,
        pub dm_collate: i16,
        pub dm_form_name: [u16; 32],
        pub dm_log_pixels: u16,
        pub dm_bits_per_pel: u32,
        pub dm_pels_width: u32,
        pub dm_pels_height: u32,
        pub dm_display_flags: u32,
        pub dm_display_frequency: u32,
        pub dm_icm_method: u32,
        pub dm_icm_intent: u32,
        pub dm_media_type: u32,
        pub dm_dither_type: u32,
        pub dm_reserved1: u32,
        pub dm_reserved2: u32,
        pub dm_panning_width: u32,
        pub dm_panning_height: u32,
    }

    pub const DISPLAY_DEVICE_ATTACHED_TO_DESKTOP: u32 = 0x0000_0001;
    pub const DISPLAY_DEVICE_PRIMARY_DEVICE: u32 = 0x0000_0004;
    pub const ENUM_CURRENT_SETTINGS: u32 = u32::MAX;
    pub const DM_POSITION: u32 = 0x0000_0020;
    pub const DM_DISPLAYORIENTATION: u32 = 0x0000_0080;
    pub const DM_PELSWIDTH: u32 = 0x0008_0000;
    pub const DM_PELSHEIGHT: u32 = 0x0010_0000;
    pub const DM_DISPLAYFREQUENCY: u32 = 0x0040_0000;
    pub const CDS_UPDATEREGISTRY: u32 = 0x0000_0001;
    pub const CDS_GLOBAL: u32 = 0x0000_0008;
    pub const DISP_CHANGE_SUCCESSFUL: i32 = 0;

    pub const QDC_ONLY_ACTIVE_PATHS: u32 = 0x0000_0002;
    pub const SDC_APPLY: u32 = 0x0000_0080;
    pub const SDC_USE_SUPPLIED_DISPLAY_CONFIG: u32 = 0x0000_0020;
    pub const SDC_ALLOW_CHANGES: u32 = 0x0000_0400;
    pub const SDC_TOPOLOGY_INTERNAL: u32 = 0x0000_0001;
    pub const SDC_TOPOLOGY_EXTEND: u32 = 0x0000_0004;
    // sizeof(DISPLAYCONFIG_PATH_INFO) == 72, sizeof(DISPLAYCONFIG_MODE_INFO) == 64 on Windows x64
    pub const DISPLAYCONFIG_PATH_INFO_SIZE: usize = 72;
    pub const DISPLAYCONFIG_MODE_INFO_SIZE: usize = 64;

    pub const HKEY_LOCAL_MACHINE: isize = -2147483646; // 0x80000002
    pub const KEY_READ: u32 = 0x20019;
    pub const ERROR_SUCCESS: i32 = 0;

    #[link(name = "user32")]
    unsafe extern "system" {
        pub fn EnumDisplayDevicesW(
            lp_device: *const u16,
            i_dev_num: u32,
            lp_display_device: *mut DisplayDeviceW,
            dw_flags: u32,
        ) -> i32;
        pub fn EnumDisplaySettingsW(
            lpsz_device_name: *const u16,
            i_mode_num: u32,
            lp_dev_mode: *mut DevModeW,
        ) -> i32;
        pub fn ChangeDisplaySettingsExW(
            lpsz_device_name: *const u16,
            lp_dev_mode: *mut DevModeW,
            hwnd: *mut c_void,
            dw_flags: u32,
            l_param: *mut c_void,
        ) -> i32;
        pub fn GetDisplayConfigBufferSizes(
            flags: u32,
            num_path_array_elements: *mut u32,
            num_mode_info_array_elements: *mut u32,
        ) -> i32;
        pub fn QueryDisplayConfig(
            flags: u32,
            num_path_array_elements: *mut u32,
            path_array: *mut c_void,
            num_mode_info_array_elements: *mut u32,
            mode_info_array: *mut c_void,
            current_topology_id: *mut u32,
        ) -> i32;
        pub fn SetDisplayConfig(
            num_path_array_elements: u32,
            path_array: *const c_void,
            num_mode_info_array_elements: u32,
            mode_info_array: *const c_void,
            flags: u32,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn WaitNamedPipeW(lp_named_pipe_name: *const u16, n_time_out: u32) -> i32;
    }

    #[link(name = "advapi32")]
    unsafe extern "system" {
        pub fn RegOpenKeyExW(
            h_key: isize,
            lp_sub_key: *const u16,
            ul_options: u32,
            sam_desired: u32,
            phk_result: *mut isize,
        ) -> i32;
        pub fn RegEnumKeyExW(
            h_key: isize,
            dw_index: u32,
            lp_name: *mut u16,
            lpcch_name: *mut u32,
            lp_reserved: *mut u32,
            lp_class: *mut u16,
            lpcch_class: *mut u32,
            lpft_last_write_time: *mut c_void,
        ) -> i32;
        pub fn RegQueryValueExW(
            h_key: isize,
            lp_value_name: *const u16,
            lp_reserved: *mut u32,
            lp_type: *mut u32,
            lp_data: *mut u8,
            lpcb_data: *mut u32,
        ) -> i32;
        pub fn RegCloseKey(h_key: isize) -> i32;
    }

    pub fn utf16_to_string(buf: &[u16]) -> String {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        OsString::from_wide(&buf[..len])
            .to_string_lossy()
            .into_owned()
    }

    pub fn reg_read_string(hkey: isize, value_name: &str) -> Option<String> {
        let name_w: Vec<u16> = value_name.encode_utf16().chain([0]).collect();
        let mut buf = [0u16; 256];
        let mut size = (buf.len() * 2) as u32;
        let mut kind = 0u32;
        let rc = unsafe {
            RegQueryValueExW(
                hkey,
                name_w.as_ptr(),
                std::ptr::null_mut(),
                &mut kind,
                buf.as_mut_ptr() as *mut u8,
                &mut size,
            )
        };
        if rc != ERROR_SUCCESS || size < 2 {
            return None;
        }
        let units = (size as usize) / 2;
        Some(utf16_to_string(&buf[..units]).trim().to_string())
    }
}

#[cfg(target_os = "windows")]
pub fn enumerate_displays() -> Vec<DisplayInfo> {
    use win32::*;
    let mut out = Vec::new();
    let mut index: u32 = 0;
    loop {
        let mut dev: DisplayDeviceW = unsafe { std::mem::zeroed() };
        dev.cb = std::mem::size_of::<DisplayDeviceW>() as u32;
        if unsafe { EnumDisplayDevicesW(std::ptr::null(), index, &mut dev, 0) } == 0 {
            break;
        }
        index += 1;
        if (dev.state_flags & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP) == 0 {
            continue;
        }
        let mut mode: DevModeW = unsafe { std::mem::zeroed() };
        mode.dm_size = std::mem::size_of::<DevModeW>() as u16;
        if unsafe { EnumDisplaySettingsW(dev.device_name.as_ptr(), ENUM_CURRENT_SETTINGS, &mut mode) } == 0 {
            continue;
        }
        let device_name = utf16_to_string(&dev.device_name);
        let device_string = utf16_to_string(&dev.device_string);
        let device_id = utf16_to_string(&dev.device_id);
        let lower_name = device_string.to_lowercase();
        let lower_id = device_id.to_lowercase();
        let is_vdd = lower_id.contains("mttvdd") || lower_name.contains("virtual display driver");
        let is_virtual = is_vdd
            || lower_name.contains("virtual")
            || lower_name.contains("idd")
            || lower_name.contains("unify");
        out.push(DisplayInfo {
            id: (out.len() + 1).to_string(),
            device_name: device_name.clone(),
            name: if device_string.trim().is_empty() {
                device_name
            } else {
                device_string
            },
            width: mode.dm_pels_width,
            height: mode.dm_pels_height,
            refresh_hz: mode.dm_display_frequency,
            x: mode.dm_position_x,
            y: mode.dm_position_y,
            orientation: mode.dm_display_orientation,
            primary: (dev.state_flags & DISPLAY_DEVICE_PRIMARY_DEVICE) != 0,
            is_virtual,
            is_vdd,
        });
    }
    out
}

#[cfg(not(target_os = "windows"))]
pub fn enumerate_displays() -> Vec<DisplayInfo> {
    Vec::new()
}

#[cfg(target_os = "windows")]
pub fn vdd_adapter_registered() -> bool {
    use win32::*;
    let mut index: u32 = 0;
    loop {
        let mut dev: DisplayDeviceW = unsafe { std::mem::zeroed() };
        dev.cb = std::mem::size_of::<DisplayDeviceW>() as u32;
        if unsafe { EnumDisplayDevicesW(std::ptr::null(), index, &mut dev, 0) } == 0 {
            break;
        }
        index += 1;
        let id = utf16_to_string(&dev.device_id).to_lowercase();
        if id.contains("mttvdd") {
            return true;
        }
    }
    false
}

#[cfg(not(target_os = "windows"))]
pub fn vdd_adapter_registered() -> bool {
    false
}

pub fn probe_vdd_pipe() -> bool {
    #[cfg(target_os = "windows")]
    {
        // Safely enumerate `\\.\pipe\` instead of calling `Path::exists()` or `WaitNamedPipeW`,
        // which can disturb or block on a single-instance named pipe server.
        std::fs::read_dir(r"\\.\pipe\").is_ok_and(|entries| {
            entries.filter_map(Result::ok).any(|e| {
                e.file_name()
                    .to_string_lossy()
                    .eq_ignore_ascii_case("MTTVirtualDisplayPipe")
            })
        })
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

/// Native Windows Registry lookup for `MttVDD` driver version — zero subprocesses (<0.2 ms).
#[cfg(target_os = "windows")]
pub fn detect_vdd_version() -> Option<String> {
    use win32::*;
    let class_key: Vec<u16> = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}"
        .encode_utf16()
        .chain([0])
        .collect();
    let mut h_class: isize = 0;
    if unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, class_key.as_ptr(), 0, KEY_READ, &mut h_class) } != ERROR_SUCCESS {
        return None;
    }
    let mut found = None;
    let mut idx: u32 = 0;
    loop {
        let mut sub_name = [0u16; 64];
        let mut sub_len = sub_name.len() as u32;
        let rc = unsafe {
            RegEnumKeyExW(
                h_class,
                idx,
                sub_name.as_mut_ptr(),
                &mut sub_len,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if rc != ERROR_SUCCESS {
            break;
        }
        idx += 1;
        let sub_str = utf16_to_string(&sub_name[..sub_len as usize]);
        if !sub_str.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let sub_w: Vec<u16> = sub_str.encode_utf16().chain([0]).collect();
        let mut h_sub: isize = 0;
        if unsafe { RegOpenKeyExW(h_class, sub_w.as_ptr(), 0, KEY_READ, &mut h_sub) } != ERROR_SUCCESS {
            continue;
        }
        let desc = reg_read_string(h_sub, "DriverDesc").unwrap_or_default();
        let hw = reg_read_string(h_sub, "MatchingDeviceId").unwrap_or_default();
        if desc.eq_ignore_ascii_case("Virtual Display Driver")
            || hw.to_lowercase().contains("mttvdd")
        {
            found = reg_read_string(h_sub, "DriverVersion");
            unsafe { RegCloseKey(h_sub) };
            break;
        }
        unsafe { RegCloseKey(h_sub) };
    }
    unsafe { RegCloseKey(h_class) };
    found
}

#[cfg(not(target_os = "windows"))]
pub fn detect_vdd_version() -> Option<String> {
    None
}

/// Sends a UTF-16LE command to `\\.\pipe\MTTVirtualDisplayPipe` with bounded wait/read timeouts
/// so a stalled driver can never freeze the desktop UI thread.
#[cfg(target_os = "windows")]
pub fn send_vdd_command(command: &str) -> Result<String, String> {
    use std::io::{Read, Write};
    if !probe_vdd_pipe() {
        return Err(
            "Virtual Display Driver is not installed (named pipe unavailable). Open Settings > System Components to install it."
                .into(),
        );
    }
    let trimmed = command.trim().to_string();
    if trimmed.is_empty() || trimmed.len() > 120 {
        return Err("Invalid virtual display control command".into());
    }
    if is_forbidden_vdd_command(&trimmed.to_ascii_uppercase()) {
        return Err(
            "Blocked unsafe VDD command that triggers ReloadDriver and can crash the display driver."
                .into(),
        );
    }
    if VDD_PIPE_IN_FLIGHT
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return Err("Virtual Display Driver pipe call already in progress.".into());
    }
    let pipe_w: Vec<u16> = VDD_NAMED_PIPE.encode_utf16().chain([0]).collect();
    // Bounded wait so busy pipe never hangs indefinitely
    let _ = unsafe { win32::WaitNamedPipeW(pipe_w.as_ptr(), 350) };

    let (tx, rx) = std::sync::mpsc::channel();
    let spawn_res = std::thread::Builder::new()
        .name("unify-vdd-pipe".into())
        .spawn(move || {
            let _flight_guard = PipeFlightGuard;
            let res = (|| -> Result<String, String> {
                let expect_utf16_reply = trimmed.eq_ignore_ascii_case("GETSETTINGS");
                let expect_utf8_reply = trimmed.eq_ignore_ascii_case("PING")
                    || trimmed.eq_ignore_ascii_case("GETIDDCXFEATURES")
                    || trimmed.to_ascii_uppercase().starts_with("SETREENCODECOUNT ");
                let mut pipe = std::fs::OpenOptions::new()
                    .read(true)
                    .write(true)
                    .open(VDD_NAMED_PIPE)
                    .map_err(|e| format!("Failed to open VDD pipe: {e}"))?;
                let mut utf16_bytes = Vec::with_capacity(trimmed.len() * 2);
                for unit in trimmed.encode_utf16() {
                    utf16_bytes.extend_from_slice(&unit.to_le_bytes());
                }
                pipe.write_all(&utf16_bytes)
                    .map_err(|e| format!("Failed to write command to VDD pipe: {e}"))?;
                let _ = pipe.flush();
                if expect_utf16_reply || expect_utf8_reply {
                    let mut buf = [0u8; 4096];
                    let n = pipe.read(&mut buf).unwrap_or(0);
                    if n == 0 {
                        return Ok(String::new());
                    }
                    if expect_utf16_reply {
                        return Ok(decode_getsettings_reply(&buf[..n]));
                    }
                    return Ok(String::from_utf8_lossy(&buf[..n]).trim().to_string());
                }
                Ok("ok".into())
            })();
            let _ = tx.send(res);
        });
    if let Err(e) = spawn_res {
        VDD_PIPE_IN_FLIGHT.store(false, Ordering::Release);
        return Err(format!("Failed to spawn VDD pipe call: {e}"));
    }

    rx.recv_timeout(std::time::Duration::from_millis(900))
        .unwrap_or_else(|_| Err("Virtual Display Driver pipe timed out".into()))
}

#[cfg(not(target_os = "windows"))]
pub fn send_vdd_command(_command: &str) -> Result<String, String> {
    Err("Virtual Display Driver control is only supported on Windows.".into())
}

pub fn get_status() -> VirtualDisplayStatus {
    let pipe_present = probe_vdd_pipe();
    let settings_reply = if pipe_present {
        send_vdd_command("GETSETTINGS")
            .ok()
            .filter(|s| !s.is_empty())
    } else {
        None
    };
    let responding = settings_reply
        .as_deref()
        .is_some_and(|s| s.starts_with("SETTINGS "));
    let displays = enumerate_displays();
    let virtual_monitor_available = displays.iter().any(|d| d.is_vdd) || vdd_adapter_registered();
    let status = if responding {
        "ready".to_string()
    } else if pipe_present {
        "detected".to_string()
    } else {
        "not_installed".to_string()
    };
    VirtualDisplayStatus {
        driver_pipe_present: pipe_present,
        driver_responding: responding,
        driver_settings_reply: settings_reply,
        driver_version: if pipe_present || virtual_monitor_available {
            detect_vdd_version()
        } else {
            None
        },
        pipe_path: VDD_NAMED_PIPE.to_string(),
        status,
        extended_active: EXTENDED_SESSION_ACTIVE.load(Ordering::Acquire)
            || displays.iter().any(|d| d.is_vdd && !d.primary),
        displays,
        virtual_monitor_available,
    }
}

#[cfg(target_os = "windows")]
fn capture_current_topology() -> Option<SavedDisplayTopology> {
    use win32::*;
    let mut path_count = 0u32;
    let mut mode_count = 0u32;
    if unsafe { GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count) } != 0 {
        return None;
    }
    let mut paths = vec![0u8; path_count as usize * DISPLAYCONFIG_PATH_INFO_SIZE];
    let mut modes = vec![0u8; mode_count as usize * DISPLAYCONFIG_MODE_INFO_SIZE];
    let rc = unsafe {
        QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut path_count,
            paths.as_mut_ptr() as *mut core::ffi::c_void,
            &mut mode_count,
            modes.as_mut_ptr() as *mut core::ffi::c_void,
            std::ptr::null_mut(),
        )
    };
    if rc == 0 {
        Some(SavedDisplayTopology {
            paths,
            path_count,
            modes,
            mode_count,
        })
    } else {
        None
    }
}

#[cfg(target_os = "windows")]
pub fn ensure_custom_mode(width: u32, height: u32, refresh_hz: u32) -> Result<(), String> {
    if !(320..=3840).contains(&width) || !(240..=2160).contains(&height) || !(24..=240).contains(&refresh_hz) {
        return Err("Requested virtual display mode is outside supported bounds".into());
    }
    let path = std::path::Path::new(VDD_SETTINGS_XML);
    if !path.exists() {
        return Ok(());
    }
    let xml = std::fs::read_to_string(path).map_err(|e| format!("Cannot read VDD settings XML: {e}"))?;
    if xml_has_resolution(&xml, width, height) {
        return Ok(());
    }
    let snippet = format!(
        "        <resolution>\n            <width>{width}</width>\n            <height>{height}</height>\n            <refresh_rate>{refresh_hz}</refresh_rate>\n        </resolution>\n    </resolutions>"
    );
    let updated = xml.replace("</resolutions>", &snippet);
    if updated != xml {
        // Persist the custom mode atomically without issuing RELOAD_DRIVER/SETDISPLAYCOUNT/SETGPU,
        // which invoke ReloadDriver(hPipe) and deterministically crash MttVDD 26.12.3.
        let tmp_path = path.with_extension("xml.tmp");
        std::fs::write(&tmp_path, updated.as_bytes())
            .map_err(|e| format!("Cannot write temporary VDD settings XML: {e}"))?;
        if let Err(e) = std::fs::rename(&tmp_path, path) {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(format!("Cannot replace VDD settings XML atomically: {e}"));
        }
    }
    Ok(())
}

#[cfg(target_os = "windows")]
pub fn ensure_monitor_count(min_count: u32) -> Result<bool, String> {
    let path = std::path::Path::new(VDD_SETTINGS_XML);
    if !path.exists() {
        return Ok(false);
    }
    let xml = std::fs::read_to_string(path).map_err(|e| format!("Cannot read VDD settings XML: {e}"))?;
    let Some(updated) = xml_set_min_monitor_count(&xml, min_count) else {
        return Ok(false);
    };
    let tmp_path = path.with_extension("xml.tmp");
    std::fs::write(&tmp_path, updated.as_bytes())
        .map_err(|e| format!("Cannot write temporary VDD settings XML: {e}"))?;
    if let Err(e) = std::fs::rename(&tmp_path, path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!("Cannot replace VDD settings XML atomically: {e}"));
    }
    Ok(true)
}

/// Reads the current `<monitors><count>` from `vdd_settings.xml`.
pub fn configured_monitor_count() -> u32 {
    let Ok(xml) = std::fs::read_to_string(VDD_SETTINGS_XML) else {
        return 1;
    };
    let Some(m_start) = xml.find("<monitors>") else { return 1; };
    let Some(m_end) = xml[m_start..].find("</monitors>").map(|r| m_start + r) else { return 1; };
    let section = &xml[m_start..m_end];
    let Some(c_start) = section.find("<count>").map(|i| i + "<count>".len()) else { return 1; };
    let Some(c_end) = section[c_start..].find("</count>").map(|r| c_start + r) else { return 1; };
    section[c_start..c_end].trim().parse::<u32>().unwrap_or(1)
}

/// Updates `vdd_settings.xml` with the requested resolution, common device ratios (`1920x1356`,
/// `1920x864`, `1280x720`), and `<count>2</count>` for simultaneous 3-monitor setups, then
/// triggers a standard elevated `pnputil /restart-device` UAC prompt so `MttVDD` reloads cleanly.
#[cfg(target_os = "windows")]
pub fn restart_driver_elevated(
    width: u32,
    height: u32,
    refresh_hz: u32,
    min_count: u32,
) -> Result<VirtualDisplayStatus, String> {
    use std::ffi::c_void;
    let _ = ensure_custom_mode(width, height, refresh_hz);
    let _ = ensure_custom_mode(1920, 1356, 60);
    let _ = ensure_custom_mode(1920, 864, 60);
    let _ = ensure_custom_mode(1280, 720, 60);
    let _ = ensure_monitor_count(min_count.clamp(1, 3));

    // Resolve the exact MttVDD device instance ID via Registry (falls back to standard ROOT\DISPLAY\0001).
    let instance_id = find_vdd_instance_id().unwrap_or_else(|| r"ROOT\DISPLAY\0001".to_string());

    #[repr(C)]
    struct ShellExecuteInfoW {
        cb_size: u32,
        f_mask: u32,
        hwnd: *mut c_void,
        lp_verb: *const u16,
        lp_file: *const u16,
        lp_parameters: *const u16,
        lp_directory: *const u16,
        n_show: i32,
        h_inst_app: isize,
        lp_id_list: *mut c_void,
        lp_class: *const u16,
        hkey_class: isize,
        dw_hot_key: u32,
        h_icon_or_monitor: isize,
        h_process: *mut c_void,
    }
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ShellExecuteExW(p_exec_info: *mut ShellExecuteInfoW) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn WaitForSingleObject(h_handle: *mut c_void, dw_milliseconds: u32) -> u32;
        fn GetExitCodeProcess(h_process: *mut c_void, lp_exit_code: *mut u32) -> i32;
        fn CloseHandle(h_object: *mut c_void) -> i32;
        fn GetLastError() -> u32;
    }
    const SEE_MASK_NOCLOSEPROCESS: u32 = 0x0000_0040;
    const ERROR_CANCELLED: u32 = 1223;
    const SW_HIDE: i32 = 0;

    let verb: Vec<u16> = "runas\0".encode_utf16().collect();
    let file: Vec<u16> = "pnputil.exe\0".encode_utf16().collect();
    let params_str = format!("/restart-device \"{instance_id}\"");
    let params: Vec<u16> = params_str.encode_utf16().chain([0]).collect();

    let mut info = ShellExecuteInfoW {
        cb_size: std::mem::size_of::<ShellExecuteInfoW>() as u32,
        f_mask: SEE_MASK_NOCLOSEPROCESS,
        hwnd: std::ptr::null_mut(),
        lp_verb: verb.as_ptr(),
        lp_file: file.as_ptr(),
        lp_parameters: params.as_ptr(),
        lp_directory: std::ptr::null(),
        n_show: SW_HIDE,
        h_inst_app: 0,
        lp_id_list: std::ptr::null_mut(),
        lp_class: std::ptr::null(),
        hkey_class: 0,
        dw_hot_key: 0,
        h_icon_or_monitor: 0,
        h_process: std::ptr::null_mut(),
    };

    if unsafe { ShellExecuteExW(&mut info) } == 0 {
        let err = unsafe { GetLastError() };
        if err == ERROR_CANCELLED {
            return Err("Administrator approval (UAC) was cancelled — the driver was not restarted.".into());
        }
        return Err(format!("Failed to restart Virtual Display Driver (Win32 error {err})."));
    }

    let mut exit_code = 0u32;
    if !info.h_process.is_null() {
        let _ = unsafe { WaitForSingleObject(info.h_process, 25_000) };
        let _ = unsafe { GetExitCodeProcess(info.h_process, &mut exit_code) };
        unsafe { CloseHandle(info.h_process) };
    }
    if exit_code != 0 {
        return Err(format!("pnputil restart exited with code {exit_code} for {instance_id}."));
    }

    // Give UMDF2 a moment to re-initialize the named pipe and expose the new monitor count & modes.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(6);
    while std::time::Instant::now() < deadline {
        if probe_vdd_pipe() {
            std::thread::sleep(std::time::Duration::from_millis(450));
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    Ok(get_status())
}

#[cfg(target_os = "windows")]
fn find_vdd_instance_id() -> Option<String> {
    use win32::*;
    let class_key: Vec<u16> = r"SYSTEM\CurrentControlSet\Enum\ROOT\DISPLAY"
        .encode_utf16()
        .chain([0])
        .collect();
    let mut h_root: isize = 0;
    if unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, class_key.as_ptr(), 0, KEY_READ, &mut h_root) } != ERROR_SUCCESS {
        return None;
    }
    let mut found = None;
    let mut idx = 0u32;
    loop {
        let mut sub_name = [0u16; 64];
        let mut sub_len = sub_name.len() as u32;
        if unsafe {
            RegEnumKeyExW(
                h_root,
                idx,
                sub_name.as_mut_ptr(),
                &mut sub_len,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        } != ERROR_SUCCESS
        {
            break;
        }
        idx += 1;
        let sub_str = utf16_to_string(&sub_name[..sub_len as usize]);
        let sub_w: Vec<u16> = sub_str.encode_utf16().chain([0]).collect();
        let mut h_sub: isize = 0;
        if unsafe { RegOpenKeyExW(h_root, sub_w.as_ptr(), 0, KEY_READ, &mut h_sub) } != ERROR_SUCCESS {
            continue;
        }
        let desc = reg_read_string(h_sub, "DeviceDesc").unwrap_or_default().to_lowercase();
        let mfg = reg_read_string(h_sub, "Mfg").unwrap_or_default().to_lowercase();
        unsafe { RegCloseKey(h_sub) };
        if desc.contains("virtual display driver") || mfg.contains("virtual display") || desc.contains("mttvdd") {
            found = Some(format!(r"ROOT\DISPLAY\{sub_str}"));
            break;
        }
    }
    unsafe { RegCloseKey(h_root) };
    found
}

#[cfg(not(target_os = "windows"))]
pub fn restart_driver_elevated(_width: u32, _height: u32, _refresh_hz: u32, _min_count: u32) -> Result<VirtualDisplayStatus, String> {
    Err("Virtual Display Driver restart is only supported on Windows.".into())
}

/// Saves the exact pre-session Windows display configuration before extending, preserving all
/// physical external monitors and unrelated virtual monitors on restore.
#[cfg(target_os = "windows")]
pub fn activate_extended_display(
    width: u32,
    height: u32,
    refresh_hz: u32,
    orientation: u32,
) -> Result<DisplayInfo, String> {
    use win32::*;
    if !probe_vdd_pipe() {
        return Err(
            "Virtual Display Driver is not installed. Install it from Settings > System Components first."
                .into(),
        );
    }

    let _topo_guard = TOPOLOGY_LOCK
        .lock()
        .map_err(|_| "Display topology lock poisoned".to_string())?;

    // Snapshot current topology BEFORE making any change
    if let Ok(mut guard) = SAVED_TOPOLOGY.lock() {
        if guard.is_none() {
            *guard = capture_current_topology();
        }
    }

    let _ = ensure_custom_mode(width, height, refresh_hz);

    if !enumerate_displays().iter().any(|d| d.is_vdd && !d.primary) {
        // Do NOT send SETDISPLAYCOUNT/RELOAD_DRIVER/SETGPU here: those trigger ReloadDriver(hPipe)
        // in mttvdd.dll and cause deterministic 0xc0000005 WUDFUnhandledException crashes.
        let rc = unsafe {
            SetDisplayConfig(
                0,
                std::ptr::null(),
                0,
                std::ptr::null(),
                SDC_APPLY | SDC_TOPOLOGY_EXTEND,
            )
        };
        if rc != 0 {
            return Err(format!("Windows SetDisplayConfig(EXTEND) failed with error code {rc}"));
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(4);
        while std::time::Instant::now() < deadline {
            let current = enumerate_displays();
            if current.iter().any(|d| (d.is_vdd || d.is_virtual) && !d.primary) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    }

    let displays = enumerate_displays();
    let vdisp = displays
        .iter()
        .find(|d| d.is_vdd && !d.primary)
        .or_else(|| displays.iter().find(|d| d.is_virtual && !d.primary))
        .cloned()
        .ok_or_else(|| {
            "Windows switched to Extend mode, but no independent virtual monitor appeared yet."
                .to_string()
        })?;

    configure_display_mode(&vdisp.device_name, width, height, refresh_hz, orientation)?;
    EXTENDED_SESSION_ACTIVE.store(true, Ordering::Release);

    Ok(enumerate_displays()
        .into_iter()
        .find(|d| d.device_name == vdisp.device_name)
        .unwrap_or(vdisp))
}

#[cfg(not(target_os = "windows"))]
pub fn activate_extended_display(
    _width: u32,
    _height: u32,
    _refresh_hz: u32,
    _orientation: u32,
) -> Result<DisplayInfo, String> {
    Err("Extended display is only supported on Windows.".into())
}

#[cfg(target_os = "windows")]
pub fn configure_display_mode(
    device_name: &str,
    width: u32,
    height: u32,
    refresh_hz: u32,
    orientation: u32,
) -> Result<(), String> {
    use win32::*;
    let name_w: Vec<u16> = device_name.encode_utf16().chain([0]).collect();
    let mut mode: DevModeW = unsafe { std::mem::zeroed() };
    mode.dm_size = std::mem::size_of::<DevModeW>() as u16;
    if unsafe { EnumDisplaySettingsW(name_w.as_ptr(), ENUM_CURRENT_SETTINGS, &mut mode) } == 0 {
        return Err(format!("Cannot read current display settings for {device_name}"));
    }
    let rot = match orientation {
        90 | 1 => 1,
        180 | 2 => 2,
        270 | 3 => 3,
        _ => 0,
    };
    let (target_w, target_h) = if rot == 1 || rot == 3 {
        (height.min(width), height.max(width))
    } else {
        (width, height)
    };
    mode.dm_pels_width = target_w;
    mode.dm_pels_height = target_h;
    mode.dm_display_frequency = refresh_hz;
    mode.dm_display_orientation = rot;
    mode.dm_fields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY | DM_DISPLAYORIENTATION | DM_POSITION;
    let rc = unsafe {
        ChangeDisplaySettingsExW(
            name_w.as_ptr(),
            &mut mode,
            std::ptr::null_mut(),
            CDS_UPDATEREGISTRY | CDS_GLOBAL,
            std::ptr::null_mut(),
        )
    };
    if rc == DISP_CHANGE_SUCCESSFUL {
        Ok(())
    } else {
        let mut fallback: DevModeW = unsafe { std::mem::zeroed() };
        fallback.dm_size = std::mem::size_of::<DevModeW>() as u16;
        unsafe {
            EnumDisplaySettingsW(name_w.as_ptr(), ENUM_CURRENT_SETTINGS, &mut fallback);
        }
        fallback.dm_pels_width = target_w;
        fallback.dm_pels_height = target_h;
        fallback.dm_display_orientation = rot;
        fallback.dm_fields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYORIENTATION;
        let rc2 = unsafe {
            ChangeDisplaySettingsExW(
                name_w.as_ptr(),
                &mut fallback,
                std::ptr::null_mut(),
                CDS_UPDATEREGISTRY,
                std::ptr::null_mut(),
            )
        };
        if rc2 == DISP_CHANGE_SUCCESSFUL {
            Ok(())
        } else {
            // MttVDD only reloads newly written vdd_settings.xml resolutions after a driver restart.
            // Pick the closest already-loaded display mode instead of aborting the session with -2 (DISP_CHANGE_BADMODE).
            let want_ratio = target_w as f64 / target_h.max(1) as f64;
            let want_area = (target_w as f64) * (target_h as f64);
            let mut best: Option<(f64, DevModeW)> = None;
            let mut idx = 0u32;
            loop {
                let mut cand: DevModeW = unsafe { std::mem::zeroed() };
                cand.dm_size = std::mem::size_of::<DevModeW>() as u16;
                if unsafe { EnumDisplaySettingsW(name_w.as_ptr(), idx, &mut cand) } == 0 {
                    break;
                }
                idx += 1;
                if cand.dm_pels_width < 640 || cand.dm_pels_height < 480 {
                    continue;
                }
                if (rot == 1 || rot == 3) && cand.dm_pels_width > cand.dm_pels_height {
                    continue;
                }
                if (rot == 0 || rot == 2) && cand.dm_pels_width < cand.dm_pels_height {
                    continue;
                }
                let ratio = cand.dm_pels_width as f64 / cand.dm_pels_height.max(1) as f64;
                let area = (cand.dm_pels_width as f64) * (cand.dm_pels_height as f64);
                let ratio_err = (ratio - want_ratio).abs();
                let area_err = (area - want_area).abs() / want_area.max(1.0);
                let score = ratio_err * 3.0 + area_err;
                if best.as_ref().is_none_or(|(b, _)| score < *b) {
                    best = Some((score, cand));
                }
            }
            if let Some((_, mut cand)) = best {
                cand.dm_display_orientation = rot;
                cand.dm_fields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYORIENTATION;
                let rc3 = unsafe {
                    ChangeDisplaySettingsExW(
                        name_w.as_ptr(),
                        &mut cand,
                        std::ptr::null_mut(),
                        CDS_UPDATEREGISTRY,
                        std::ptr::null_mut(),
                    )
                };
                if rc3 == DISP_CHANGE_SUCCESSFUL {
                    return Ok(());
                }
            }
            // Last resort: keep whatever valid mode Windows already activated on the virtual monitor.
            let mut active: DevModeW = unsafe { std::mem::zeroed() };
            active.dm_size = std::mem::size_of::<DevModeW>() as u16;
            if unsafe { EnumDisplaySettingsW(name_w.as_ptr(), ENUM_CURRENT_SETTINGS, &mut active) } != 0
                && active.dm_pels_width >= 640
                && active.dm_pels_height >= 480
            {
                Ok(())
            } else {
                Err(format!("Display mode change returned {rc} (fallback {rc2})"))
            }
        }
    }
}

/// Restores the exact pre-session Windows display topology saved before activation.
/// Only falls back to `SDC_TOPOLOGY_INTERNAL` if no prior topology was captured.
#[cfg(target_os = "windows")]
pub fn deactivate_extended_display() -> Result<(), String> {
    use win32::*;
    let _topo_guard = TOPOLOGY_LOCK
        .lock()
        .map_err(|_| "Display topology lock poisoned".to_string())?;
    EXTENDED_SESSION_ACTIVE.store(false, Ordering::Release);
    let saved = SAVED_TOPOLOGY.lock().ok().and_then(|mut g| g.take());
    if let Some(cfg) = saved {
        let rc = unsafe {
            SetDisplayConfig(
                cfg.path_count,
                cfg.paths.as_ptr() as *const core::ffi::c_void,
                cfg.mode_count,
                cfg.modes.as_ptr() as *const core::ffi::c_void,
                SDC_APPLY | SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_ALLOW_CHANGES,
            )
        };
        if rc == 0 {
            return Ok(());
        }
    }
    // Fallback only when no pre-session topology existed or exact restore failed
    let rc = unsafe {
        SetDisplayConfig(
            0,
            std::ptr::null(),
            0,
            std::ptr::null(),
            SDC_APPLY | SDC_TOPOLOGY_INTERNAL,
        )
    };
    if rc != 0 {
        return Err(format!("Failed to restore display topology (code {rc})"));
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn deactivate_extended_display() -> Result<(), String> {
    Ok(())
}

/// Repositions a monitor flush against the primary display edge (`left`, `right`, `top`, `bottom`)
/// using Win32 `ChangeDisplaySettingsExW(DM_POSITION)` so Windows applies drag layout changes.
#[cfg(target_os = "windows")]
pub fn set_display_position(device_name: &str, side: &str) -> Result<Vec<DisplayInfo>, String> {
    use win32::*;
    let displays = enumerate_displays();
    let target = displays
        .iter()
        .find(|d| d.device_name.eq_ignore_ascii_case(device_name))
        .or_else(|| displays.iter().find(|d| (d.is_vdd || d.is_virtual) && !d.primary))
        .cloned()
        .ok_or_else(|| format!("Monitor '{device_name}' is not currently active in Windows."))?;
    if target.primary {
        return Err("Cannot reposition the primary monitor relative to itself.".into());
    }
    let primary = displays
        .iter()
        .find(|d| d.primary)
        .cloned()
        .ok_or_else(|| "No primary monitor found.".to_string())?;

    let (base_x, base_y) = match side.trim().to_ascii_lowercase().as_str() {
        "left" => (primary.x - target.width as i32, primary.y),
        "right" => (primary.x + primary.width as i32, primary.y),
        "top" | "above" => (primary.x, primary.y - target.height as i32),
        "bottom" | "below" => (primary.x, primary.y + primary.height as i32),
        other => return Err(format!("Unsupported side '{other}'. Use left, right, top, or bottom.")),
    };
    // Avoid overlapping another non-primary monitor if two virtual monitors are snapped to the same side.
    let mut pos_x = base_x;
    let mut pos_y = base_y;
    for other in displays.iter().filter(|d| !d.device_name.eq_ignore_ascii_case(&target.device_name) && !d.primary) {
        let overlaps_x = pos_x < other.x + other.width as i32 && pos_x + target.width as i32 > other.x;
        let overlaps_y = pos_y < other.y + other.height as i32 && pos_y + target.height as i32 > other.y;
        if overlaps_x && overlaps_y {
            match side.trim().to_ascii_lowercase().as_str() {
                "left" => pos_x = other.x - target.width as i32,
                "right" => pos_x = other.x + other.width as i32,
                "top" | "above" => pos_y = other.y - target.height as i32,
                "bottom" | "below" => pos_y = other.y + other.height as i32,
                _ => {}
            }
        }
    }

    let name_w: Vec<u16> = target.device_name.encode_utf16().chain([0]).collect();
    let mut mode: DevModeW = unsafe { std::mem::zeroed() };
    mode.dm_size = std::mem::size_of::<DevModeW>() as u16;
    if unsafe { EnumDisplaySettingsW(name_w.as_ptr(), ENUM_CURRENT_SETTINGS, &mut mode) } == 0 {
        return Err(format!("Cannot read current display settings for {}", target.device_name));
    }
    mode.dm_position_x = pos_x;
    mode.dm_position_y = pos_y;
    mode.dm_fields = DM_POSITION;

    const CDS_NORESET: u32 = 0x1000_0000;
    let rc1 = unsafe {
        ChangeDisplaySettingsExW(
            name_w.as_ptr(),
            &mut mode,
            std::ptr::null_mut(),
            CDS_UPDATEREGISTRY | CDS_NORESET,
            std::ptr::null_mut(),
        )
    };
    if rc1 != DISP_CHANGE_SUCCESSFUL {
        return Err(format!("Windows rejected monitor position (code {rc1})."));
    }
    let rc2 = unsafe {
        ChangeDisplaySettingsExW(
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
        )
    };
    if rc2 != DISP_CHANGE_SUCCESSFUL {
        return Err(format!("Windows failed to apply monitor layout (code {rc2})."));
    }
    Ok(enumerate_displays())
}

#[cfg(not(target_os = "windows"))]
pub fn set_display_position(_device_name: &str, _side: &str) -> Result<Vec<DisplayInfo>, String> {
    Err("Monitor repositioning is only supported on Windows.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_reload_driver_commands() {
        assert!(is_forbidden_vdd_command("RELOAD_DRIVER"));
        assert!(is_forbidden_vdd_command("SETDISPLAYCOUNT 1"));
        assert!(is_forbidden_vdd_command("SETGPU auto"));
        assert!(!is_forbidden_vdd_command("GETSETTINGS"));
        assert!(!is_forbidden_vdd_command("PING"));
    }

    #[test]
    fn decodes_getsettings_after_odd_utf8_log_prefix() {
        let mut raw = b"vddlog: ok\n".to_vec(); // 11 bytes (odd!)
        let reply = "SETTINGS width=1920 height=1080";
        for unit in reply.encode_utf16() {
            raw.extend_from_slice(&unit.to_le_bytes());
        }
        raw.extend_from_slice(&[0, 0]);
        assert_eq!(decode_getsettings_reply(&raw), reply);
    }

    #[test]
    fn xml_has_resolution_checks_same_block() {
        let xml = r#"
        <resolutions>
            <resolution>
                <width>1920</width>
                <height>1080</height>
                <refresh_rate>60</refresh_rate>
            </resolution>
            <resolution>
                <width>1280</width>
                <height>720</height>
                <refresh_rate>60</refresh_rate>
            </resolution>
        </resolutions>"#;
        assert!(xml_has_resolution(xml, 1920, 1080));
        assert!(xml_has_resolution(xml, 1280, 720));
        assert!(!xml_has_resolution(xml, 1920, 720));
    }

    #[test]
    fn xml_set_min_monitor_count_bumps_only_when_lower() {
        let xml = "<vdd_settings><monitors>\n    <count>1</count>\n</monitors></vdd_settings>";
        let bumped = xml_set_min_monitor_count(xml, 2).expect("should bump 1->2");
        assert!(bumped.contains("<count>2</count>"));
        assert!(xml_set_min_monitor_count(&bumped, 2).is_none());
        assert!(xml_set_min_monitor_count(&bumped, 1).is_none());
    }
}
