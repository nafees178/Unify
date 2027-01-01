//! Pure-Rust Windows Virtual Camera shared-memory producer and session controller.
//!
//! Matches the exact binary layout of `native/windows/virtual-camera/include/virtual_camera_protocol.hpp`:
//!   - CLSID: `{D4A7C3E2-6B91-4F58-A2E4-9C1F3B8D7E52}`
//!   - Shared memory: `Global\UnifyVirtualCam_v1` (with `Local\UnifyVirtualCam_v1` fallback)
//!   - Double-buffered pixel slots (max 1920x1080 BGRA32 = 8,294,400 bytes per slot)
//!   - Formats: NV12 (`1`) and BGRA (`2`)
//!
//! Wire into `main.rs` with:
//!   `mod virtual_camera;`
//!   and expose Tauri commands wrapping `status()`, `start_session()`, and `stop_session()`.

use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

pub const VCAM_CLSID_STR: &str = "{D4A7C3E2-6B91-4F58-A2E4-9C1F3B8D7E52}";
pub const VCAM_FRIENDLY_NAME: &str = "Unify Camera";
pub const VCAM_SHM_GLOBAL: &str = r"Global\UnifyVirtualCam_v1";
pub const VCAM_SHM_LOCAL: &str = r"Local\UnifyVirtualCam_v1";

pub const VCAM_MAGIC: u32 = 0x4356_4E55; // "UNVC" little-endian
pub const VCAM_VERSION: u32 = 1;
pub const VCAM_MAX_WIDTH: u32 = 1920;
pub const VCAM_MAX_HEIGHT: u32 = 1080;
pub const VCAM_SLOT_BYTES: usize = (VCAM_MAX_WIDTH * VCAM_MAX_HEIGHT * 4) as usize;
pub const VCAM_HEADER_BYTES: usize = 64;
pub const VCAM_MAPPING_BYTES: usize = VCAM_HEADER_BYTES + VCAM_SLOT_BYTES * 2;

pub const VCAM_FMT_NV12: u32 = 1;
pub const VCAM_FMT_BGRA: u32 = 2;

/// Binary-identical to C++ `UnifyVCamHeader` in `virtual_camera_protocol.hpp`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct VcamHeader {
    pub magic: u32,           // offset 0
    pub version: u32,         // offset 4
    pub width: u32,           // offset 8
    pub height: u32,          // offset 12
    pub stride: u32,          // offset 16
    pub format: u32,          // offset 20: 1 = NV12, 2 = BGRA
    pub slot_capacity: u32,   // offset 24
    pub active_slot: u32,     // offset 28: 0 or 1
    pub sequence: u64,        // offset 32: monotonic counter, release-stored after pixel write
    pub timestamp_100ns: i64, // offset 40
    pub updated_unix_ms: i64, // offset 48
    pub data_bytes: u32,      // offset 56
    pub reserved: u32,        // offset 60
}

#[derive(Debug, Clone, Serialize)]
pub struct VirtualCameraStatus {
    pub clsid: String,
    pub dll_present: bool,
    pub dll_path: Option<String>,
    pub clsid_registered: bool,
    pub registered_server_path: Option<String>,
    pub session_active: bool,
    pub shared_memory_name: Option<String>,
    pub frames_written: u64,
    pub details: String,
}

pub fn find_vcam_dll() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    let push_ancestors = |start: &Path, out: &mut Vec<PathBuf>| {
        let mut base = Some(start);
        for _ in 0..7 {
            if let Some(b) = base {
                out.push(b.join("unify_vcam.dll"));
                out.push(b.join("vcam").join("unify_vcam.dll"));
                out.push(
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
    };
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            push_ancestors(dir, &mut candidates);
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        push_ancestors(&cwd, &mut candidates);
    }
    candidates.into_iter().find(|p| p.exists())
}

fn unix_ms_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn clamp_u8(v: i32) -> u8 {
    v.clamp(0, 255) as u8
}

/// Converts tightly packed RGBA8888 (`width * height * 4`) to NV12 (`width * height * 3 / 2`)
/// using BT.601 limited-range coefficients matching `frame_reader.cpp`.
pub fn rgba_to_nv12(rgba: &[u8], width: u32, height: u32, out: &mut [u8]) -> Result<(), String> {
    if width < 2 || height < 2 || width % 2 != 0 || height % 2 != 0 {
        return Err("NV12 dimensions must be even and at least 2x2".into());
    }
    let w = width as usize;
    let h = height as usize;
    let expected_in = w * h * 4;
    let expected_out = w * h * 3 / 2;
    if rgba.len() < expected_in {
        return Err(format!(
            "RGBA input buffer too small: got {}, need {expected_in}",
            rgba.len()
        ));
    }
    if out.len() < expected_out {
        return Err(format!(
            "NV12 output buffer too small: got {}, need {expected_out}",
            out.len()
        ));
    }

    let (y_plane, uv_plane) = out[..expected_out].split_at_mut(w * h);

    for y in 0..h {
        let row_in = y * w * 4;
        let row_y = y * w;
        for x in 0..w {
            let p = row_in + x * 4;
            let r = rgba[p] as i32;
            let g = rgba[p + 1] as i32;
            let b = rgba[p + 2] as i32;
            y_plane[row_y + x] = clamp_u8(((66 * r + 129 * g + 25 * b + 128) >> 8) + 16);
        }
    }

    for y in (0..h).step_by(2) {
        let uv_row = (y / 2) * w;
        for x in (0..w).step_by(2) {
            let mut r_sum = 0i32;
            let mut g_sum = 0i32;
            let mut b_sum = 0i32;
            for dy in 0..2 {
                for dx in 0..2 {
                    let p = ((y + dy) * w + (x + dx)) * 4;
                    r_sum += rgba[p] as i32;
                    g_sum += rgba[p + 1] as i32;
                    b_sum += rgba[p + 2] as i32;
                }
            }
            let r = r_sum / 4;
            let g = g_sum / 4;
            let b = b_sum / 4;
            uv_plane[uv_row + x] = clamp_u8(((-38 * r - 74 * g + 112 * b + 128) >> 8) + 128);
            uv_plane[uv_row + x + 1] = clamp_u8(((112 * r - 94 * g - 18 * b + 128) >> 8) + 128);
        }
    }
    Ok(())
}

/// Writes a frame into a raw double-buffered shared-memory slice (header + 2 slots).
/// Extracted so both Win32 shared memory and unit tests share identical logic.
fn write_frame_to_buffer(
    buf: &mut [u8],
    width: u32,
    height: u32,
    stride: u32,
    format: u32,
    pixels: &[u8],
    timestamp_100ns: i64,
    updated_unix_ms: i64,
) -> Result<u64, String> {
    if buf.len() < VCAM_MAPPING_BYTES {
        return Err("Shared memory buffer smaller than expected mapping size".into());
    }
    if width < 2 || height < 2 || width > VCAM_MAX_WIDTH || height > VCAM_MAX_HEIGHT {
        return Err(format!("Unsupported frame size: {width}x{height}"));
    }
    if pixels.is_empty() || pixels.len() > VCAM_SLOT_BYTES {
        return Err(format!(
            "Frame byte length {} out of bounds (max {VCAM_SLOT_BYTES})",
            pixels.len()
        ));
    }

    let hdr_ptr = buf.as_mut_ptr() as *mut VcamHeader;
    let (next_slot, next_seq) = unsafe {
        let prev_seq = AtomicU64::from_ptr(std::ptr::addr_of_mut!((*hdr_ptr).sequence))
            .load(Ordering::Relaxed);
        let prev_slot = (*hdr_ptr).active_slot;
        let slot = if prev_seq == 0 {
            0u32
        } else {
            1u32 - (prev_slot & 1u32)
        };
        (slot, prev_seq.wrapping_add(1))
    };

    let slot_offset = VCAM_HEADER_BYTES + (next_slot as usize) * VCAM_SLOT_BYTES;
    buf[slot_offset..slot_offset + pixels.len()].copy_from_slice(pixels);

    unsafe {
        (*hdr_ptr).magic = VCAM_MAGIC;
        (*hdr_ptr).version = VCAM_VERSION;
        (*hdr_ptr).width = width;
        (*hdr_ptr).height = height;
        (*hdr_ptr).stride = stride;
        (*hdr_ptr).format = format;
        (*hdr_ptr).slot_capacity = VCAM_SLOT_BYTES as u32;
        (*hdr_ptr).active_slot = next_slot;
        (*hdr_ptr).timestamp_100ns = timestamp_100ns;
        (*hdr_ptr).updated_unix_ms = updated_unix_ms;
        (*hdr_ptr).data_bytes = pixels.len() as u32;
        (*hdr_ptr).reserved = 0;

        // Release store so the C++ reader observes the completed slot bytes and header fields.
        AtomicU64::from_ptr(std::ptr::addr_of_mut!((*hdr_ptr).sequence))
            .store(next_seq, Ordering::Release);
    }

    Ok(next_seq)
}

#[cfg(target_os = "windows")]
mod platform {
    use super::*;
    use std::ffi::{c_void, OsStr, OsString};
    use std::os::windows::ffi::{OsStrExt, OsStringExt};

    const INVALID_HANDLE_VALUE: isize = -1;
    const PAGE_READWRITE: u32 = 0x04;
    const FILE_MAP_WRITE: u32 = 0x0002;
    const FILE_MAP_READ: u32 = 0x0004;
    const HKEY_LOCAL_MACHINE: isize = -2147483646; // 0x80000002
    const KEY_READ: u32 = 0x20019;
    const REG_SZ: u32 = 1;

    type StartSessionFn = unsafe extern "system" fn(*const u16) -> i32;
    type StopSessionFn = unsafe extern "system" fn() -> i32;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateFileMappingW(
            h_file: isize,
            lp_file_mapping_attributes: *const c_void,
            fl_protect: u32,
            dw_maximum_size_high: u32,
            dw_maximum_size_low: u32,
            lp_name: *const u16,
        ) -> isize;
        fn MapViewOfFile(
            h_file_mapping_object: isize,
            dw_desired_access: u32,
            dw_file_offset_high: u32,
            dw_file_offset_low: u32,
            dw_number_of_bytes_to_map: usize,
        ) -> *mut c_void;
        fn UnmapViewOfFile(lp_base_address: *const c_void) -> i32;
        fn CloseHandle(h_object: *mut c_void) -> i32;
        fn LoadLibraryW(lp_lib_file_name: *const u16) -> isize;
        fn GetProcAddress(h_module: isize, lp_proc_name: *const u8) -> *const c_void;
        fn GetLastError() -> u32;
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

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    pub fn read_registered_server_path() -> Option<String> {
        let subkey = format!(r"SOFTWARE\Classes\CLSID\{VCAM_CLSID_STR}\InprocServer32");
        let wide_sub = to_wide(&subkey);
        let mut hkey: isize = 0;
        if unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, wide_sub.as_ptr(), 0, KEY_READ, &mut hkey) } != 0
        {
            return None;
        }
        let mut buf = [0u16; 512];
        let mut len = (buf.len() * 2) as u32;
        let mut reg_type = 0u32;
        let res = unsafe {
            RegQueryValueExW(
                hkey,
                std::ptr::null(),
                std::ptr::null_mut(),
                &mut reg_type,
                buf.as_mut_ptr() as *mut u8,
                &mut len,
            )
        };
        unsafe { RegCloseKey(hkey) };
        if res != 0 || reg_type != REG_SZ {
            return None;
        }
        let chars = (len as usize / 2).min(buf.len());
        let nul = buf[..chars].iter().position(|&c| c == 0).unwrap_or(chars);
        let val = OsString::from_wide(&buf[..nul])
            .to_string_lossy()
            .trim()
            .to_string();
        if val.is_empty() {
            None
        } else {
            Some(val)
        }
    }

    pub struct SharedMemoryWriter {
        handle: isize,
        view: *mut u8,
        name: String,
        scratch_nv12: Vec<u8>,
        frames_written: u64,
    }

    unsafe impl Send for SharedMemoryWriter {}

    impl SharedMemoryWriter {
        pub fn create() -> Result<Self, String> {
            let size_high = ((VCAM_MAPPING_BYTES as u64) >> 32) as u32;
            let size_low = (VCAM_MAPPING_BYTES as u64 & 0xFFFF_FFFF) as u32;

            for candidate in [VCAM_SHM_GLOBAL, VCAM_SHM_LOCAL] {
                let wide = to_wide(candidate);
                let handle = unsafe {
                    CreateFileMappingW(
                        INVALID_HANDLE_VALUE,
                        std::ptr::null(),
                        PAGE_READWRITE,
                        size_high,
                        size_low,
                        wide.as_ptr(),
                    )
                };
                if handle == 0 {
                    continue;
                }
                let view = unsafe {
                    MapViewOfFile(handle, FILE_MAP_WRITE | FILE_MAP_READ, 0, 0, VCAM_MAPPING_BYTES)
                };
                if view.is_null() {
                    unsafe { CloseHandle(handle as *mut c_void) };
                    continue;
                }
                return Ok(Self {
                    handle,
                    view: view as *mut u8,
                    name: candidate.to_string(),
                    scratch_nv12: Vec::new(),
                    frames_written: 0,
                });
            }
            let err = unsafe { GetLastError() };
            Err(format!("Failed to create virtual camera shared memory (Win32 error {err})"))
        }

        pub fn name(&self) -> &str {
            &self.name
        }

        pub fn frames_written(&self) -> u64 {
            self.frames_written
        }

        #[allow(dead_code)]
        pub fn write_nv12(
            &mut self,
            width: u32,
            height: u32,
            stride: u32,
            nv12: &[u8],
            timestamp_100ns: i64,
        ) -> Result<u64, String> {
            let slice = unsafe { std::slice::from_raw_parts_mut(self.view, VCAM_MAPPING_BYTES) };
            let seq = write_frame_to_buffer(
                slice,
                width,
                height,
                stride,
                VCAM_FMT_NV12,
                nv12,
                timestamp_100ns,
                unix_ms_now(),
            )?;
            self.frames_written = seq;
            Ok(seq)
        }

        #[allow(dead_code)]
        pub fn write_bgra(
            &mut self,
            width: u32,
            height: u32,
            stride: u32,
            bgra: &[u8],
            timestamp_100ns: i64,
        ) -> Result<u64, String> {
            let slice = unsafe { std::slice::from_raw_parts_mut(self.view, VCAM_MAPPING_BYTES) };
            let seq = write_frame_to_buffer(
                slice,
                width,
                height,
                stride,
                VCAM_FMT_BGRA,
                bgra,
                timestamp_100ns,
                unix_ms_now(),
            )?;
            self.frames_written = seq;
            Ok(seq)
        }

        pub fn write_rgba_as_nv12(
            &mut self,
            width: u32,
            height: u32,
            rgba: &[u8],
            timestamp_100ns: i64,
        ) -> Result<u64, String> {
            let needed = (width as usize) * (height as usize) * 3 / 2;
            if self.scratch_nv12.len() < needed {
                self.scratch_nv12.resize(needed, 0);
            }
            rgba_to_nv12(rgba, width, height, &mut self.scratch_nv12[..needed])?;
            let slice = unsafe { std::slice::from_raw_parts_mut(self.view, VCAM_MAPPING_BYTES) };
            let seq = write_frame_to_buffer(
                slice,
                width,
                height,
                width,
                VCAM_FMT_NV12,
                &self.scratch_nv12[..needed],
                timestamp_100ns,
                unix_ms_now(),
            )?;
            self.frames_written = seq;
            Ok(seq)
        }
    }

    impl Drop for SharedMemoryWriter {
        fn drop(&mut self) {
            if !self.view.is_null() {
                unsafe { UnmapViewOfFile(self.view as *const c_void) };
                self.view = std::ptr::null_mut();
            }
            if self.handle != 0 {
                unsafe { CloseHandle(self.handle as *mut c_void) };
                self.handle = 0;
            }
        }
    }

    pub struct LoadedVcamLibrary {
        module: isize,
        start_fn: StartSessionFn,
        stop_fn: StopSessionFn,
    }

    impl LoadedVcamLibrary {
        pub fn load(path: &Path) -> Result<Self, String> {
            let wide = to_wide(&path.to_string_lossy());
            let module = unsafe { LoadLibraryW(wide.as_ptr()) };
            if module == 0 {
                let err = unsafe { GetLastError() };
                return Err(format!(
                    "Failed to load {} (Win32 error {err})",
                    path.display()
                ));
            }
            let start_ptr = unsafe { GetProcAddress(module, b"UnifyVCamStartSession\0".as_ptr()) };
            let stop_ptr = unsafe { GetProcAddress(module, b"UnifyVCamStopSession\0".as_ptr()) };
            if start_ptr.is_null() || stop_ptr.is_null() {
                return Err("unify_vcam.dll is missing required session exports".into());
            }
            let _ = module;
            Ok(Self {
                module,
                start_fn: unsafe { std::mem::transmute(start_ptr) },
                stop_fn: unsafe { std::mem::transmute(stop_ptr) },
            })
        }

        pub fn start_session(&self, friendly_name: &str) -> Result<(), String> {
            let wide = to_wide(friendly_name);
            let hr = unsafe { (self.start_fn)(wide.as_ptr()) };
            if hr < 0 {
                return Err(format!(
                    "UnifyVCamStartSession failed with HRESULT 0x{:08X}. Ensure register-vcam.ps1 was run as Administrator.",
                    hr as u32
                ));
            }
            Ok(())
        }

        pub fn stop_session(&self) -> Result<(), String> {
            let hr = unsafe { (self.stop_fn)() };
            if hr < 0 {
                return Err(format!(
                    "UnifyVCamStopSession failed with HRESULT 0x{:08X}",
                    hr as u32
                ));
            }
            Ok(())
        }

        #[allow(dead_code)]
        pub fn module_handle(&self) -> isize {
            self.module
        }
    }

    const SEE_MASK_NOCLOSEPROCESS: u32 = 0x0000_0040;
    const INFINITE_WAIT_MS: u32 = 60_000;
    const WAIT_OBJECT_0: u32 = 0;
    const ERROR_CANCELLED: u32 = 1223;
    const SW_HIDE: i32 = 0;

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
    }

    /// Invokes `regsvr32.exe` elevated via Win32 `ShellExecuteExW("runas", ...)`,
    /// waits for completion, and returns the exit code.
    pub fn run_regsvr32_elevated(dll_path: &Path, unregister: bool) -> Result<u32, String> {
        let verb = to_wide("runas");
        let file = to_wide("regsvr32.exe");
        let params_str = if unregister {
            format!("/s /u \"{}\"", dll_path.display())
        } else {
            format!("/s \"{}\"", dll_path.display())
        };
        let params = to_wide(&params_str);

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

        let ok = unsafe { ShellExecuteExW(&mut info) };
        if ok == 0 {
            let err = unsafe { GetLastError() };
            if err == ERROR_CANCELLED {
                return Err("Administrator approval (UAC) was cancelled.".into());
            }
            return Err(format!(
                "Failed to launch elevated regsvr32.exe (Win32 error {err})."
            ));
        }

        let mut exit_code = 0u32;
        if !info.h_process.is_null() {
            let wait_res = unsafe { WaitForSingleObject(info.h_process, INFINITE_WAIT_MS) };
            if wait_res == WAIT_OBJECT_0 {
                let _ = unsafe { GetExitCodeProcess(info.h_process, &mut exit_code) };
            }
            unsafe { CloseHandle(info.h_process) };
        }
        Ok(exit_code)
    }
}

#[cfg(target_os = "windows")]
struct VcamState {
    writer: Option<platform::SharedMemoryWriter>,
    library: Option<platform::LoadedVcamLibrary>,
    session_active: bool,
}

#[cfg(target_os = "windows")]
static STATE: Mutex<VcamState> = Mutex::new(VcamState {
    writer: None,
    library: None,
    session_active: false,
});

#[cfg(target_os = "windows")]
pub fn status() -> VirtualCameraStatus {
    let dll = find_vcam_dll();
    let reg_path = platform::read_registered_server_path();
    let clsid_registered = reg_path.is_some();
    let (session_active, shm_name, frames_written) = STATE
        .lock()
        .ok()
        .map(|s| {
            (
                s.session_active,
                s.writer.as_ref().map(|w| w.name().to_string()),
                s.writer.as_ref().map(|w| w.frames_written()).unwrap_or(0),
            )
        })
        .unwrap_or((false, None, 0));

    let details = if session_active {
        format!(
            "Virtual camera '{VCAM_FRIENDLY_NAME}' active ({}, {frames_written} frame(s) published).",
            shm_name.as_deref().unwrap_or("no shm")
        )
    } else if clsid_registered {
        format!("COM server registered ({VCAM_CLSID_STR}). Start a session to expose '{VCAM_FRIENDLY_NAME}'.")
    } else if let Some(ref p) = dll {
        format!(
            "DLL built at {} but not registered. Run register-vcam.ps1 (one-time admin regsvr32).",
            p.display()
        )
    } else {
        "unify_vcam.dll not built yet. Run native/windows/virtual-camera/build-vcam.ps1.".into()
    };

    VirtualCameraStatus {
        clsid: VCAM_CLSID_STR.into(),
        dll_present: dll.is_some(),
        dll_path: dll.map(|p| p.display().to_string()),
        clsid_registered,
        registered_server_path: reg_path,
        session_active,
        shared_memory_name: shm_name,
        frames_written,
        details,
    }
}

#[cfg(target_os = "windows")]
pub fn start_session(friendly_name: Option<&str>) -> Result<String, String> {
    let mut state = STATE.lock().map_err(|_| "Virtual camera state poisoned".to_string())?;
    if state.session_active {
        return Ok(state
            .writer
            .as_ref()
            .map(|w| w.name().to_string())
            .unwrap_or_default());
    }

    let dll_path = find_vcam_dll()
        .ok_or_else(|| "unify_vcam.dll not found. Build native/windows/virtual-camera first.".to_string())?;
    if platform::read_registered_server_path().is_none() {
        return Err(format!(
            "Unify Virtual Camera CLSID {VCAM_CLSID_STR} is not registered. Run: regsvr32 \"{}\"",
            dll_path.display()
        ));
    }

    if state.writer.is_none() {
        state.writer = Some(platform::SharedMemoryWriter::create()?);
    }
    if state.library.is_none() {
        state.library = Some(platform::LoadedVcamLibrary::load(&dll_path)?);
    }

    let name = friendly_name
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(VCAM_FRIENDLY_NAME);
    if let Some(lib) = state.library.as_ref() {
        let _ = lib.module_handle();
        lib.start_session(name)?;
    }

    state.session_active = true;
    Ok(state
        .writer
        .as_ref()
        .map(|w| w.name().to_string())
        .unwrap_or_default())
}

#[cfg(target_os = "windows")]
pub fn stop_session() -> Result<(), String> {
    let mut state = STATE.lock().map_err(|_| "Virtual camera state poisoned".to_string())?;
    let mut err = None;
    if let Some(lib) = state.library.as_ref() {
        if let Err(e) = lib.stop_session() {
            err = Some(e);
        }
    }
    state.session_active = false;
    state.writer = None;
    match err {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

#[cfg(target_os = "windows")]
pub fn write_rgba_frame(width: u32, height: u32, rgba: &[u8], timestamp_100ns: i64) -> Result<u64, String> {
    let mut state = STATE.lock().map_err(|_| "Virtual camera state poisoned".to_string())?;
    if state.writer.is_none() {
        state.writer = Some(platform::SharedMemoryWriter::create()?);
    }
    state
        .writer
        .as_mut()
        .unwrap()
        .write_rgba_as_nv12(width, height, rgba, timestamp_100ns)
}

#[cfg(target_os = "windows")]
pub fn register_vcam_elevated() -> Result<String, String> {
    let dll_path = find_vcam_dll().ok_or_else(|| {
        "unify_vcam.dll not found. Build native/windows/virtual-camera first.".to_string()
    })?;
    let exit_code = platform::run_regsvr32_elevated(&dll_path, false)?;
    // Verify registry briefly in case regsvr32 committed just after exit.
    let mut registered = platform::read_registered_server_path().is_some();
    if !registered {
        for _ in 0..5 {
            std::thread::sleep(std::time::Duration::from_millis(120));
            if platform::read_registered_server_path().is_some() {
                registered = true;
                break;
            }
        }
    }
    if exit_code != 0 || !registered {
        return Err(format!(
            "Virtual camera registration failed (regsvr32 exit code {exit_code}). Ensure {} is a valid 64-bit COM DLL.",
            dll_path.display()
        ));
    }
    Ok(format!(
        "Unify Virtual Camera ({VCAM_CLSID_STR}) registered from {}.",
        dll_path.display()
    ))
}

#[cfg(target_os = "windows")]
pub fn unregister_vcam_elevated() -> Result<String, String> {
    let _ = stop_session();
    let dll_path = platform::read_registered_server_path()
        .map(PathBuf::from)
        .filter(|p| p.exists())
        .or_else(find_vcam_dll)
        .ok_or_else(|| {
            "unify_vcam.dll not found to unregister. Remove the CLSID manually only if the DLL was deleted.".to_string()
        })?;
    let exit_code = platform::run_regsvr32_elevated(&dll_path, true)?;
    let mut still_registered = platform::read_registered_server_path().is_some();
    if still_registered {
        for _ in 0..5 {
            std::thread::sleep(std::time::Duration::from_millis(120));
            if platform::read_registered_server_path().is_none() {
                still_registered = false;
                break;
            }
        }
    }
    if exit_code != 0 || still_registered {
        return Err(format!(
            "Virtual camera unregistration failed (regsvr32 exit code {exit_code})."
        ));
    }
    Ok(format!(
        "Unify Virtual Camera ({VCAM_CLSID_STR}) unregistered cleanly."
    ))
}

#[cfg(target_os = "windows")]
#[allow(dead_code)]
pub fn write_nv12_frame(width: u32, height: u32, stride: u32, nv12: &[u8], timestamp_100ns: i64) -> Result<u64, String> {
    let mut state = STATE.lock().map_err(|_| "Virtual camera state poisoned".to_string())?;
    if state.writer.is_none() {
        state.writer = Some(platform::SharedMemoryWriter::create()?);
    }
    state
        .writer
        .as_mut()
        .unwrap()
        .write_nv12(width, height, stride, nv12, timestamp_100ns)
}

#[cfg(target_os = "windows")]
#[allow(dead_code)]
pub fn write_bgra_frame(width: u32, height: u32, stride: u32, bgra: &[u8], timestamp_100ns: i64) -> Result<u64, String> {
    let mut state = STATE.lock().map_err(|_| "Virtual camera state poisoned".to_string())?;
    if state.writer.is_none() {
        state.writer = Some(platform::SharedMemoryWriter::create()?);
    }
    state
        .writer
        .as_mut()
        .unwrap()
        .write_bgra(width, height, stride, bgra, timestamp_100ns)
}

#[cfg(not(target_os = "windows"))]
pub fn status() -> VirtualCameraStatus {
    VirtualCameraStatus {
        clsid: VCAM_CLSID_STR.into(),
        dll_present: false,
        dll_path: None,
        clsid_registered: false,
        registered_server_path: None,
        session_active: false,
        shared_memory_name: None,
        frames_written: 0,
        details: "Windows 11 Media Foundation virtual camera is only supported on Windows.".into(),
    }
}

#[cfg(not(target_os = "windows"))]
pub fn start_session(_friendly_name: Option<&str>) -> Result<String, String> {
    Err("Virtual camera is only supported on Windows.".into())
}

#[cfg(not(target_os = "windows"))]
pub fn stop_session() -> Result<(), String> {
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn write_rgba_frame(_w: u32, _h: u32, _rgba: &[u8], _ts: i64) -> Result<u64, String> {
    Err("Virtual camera is only supported on Windows.".into())
}

#[cfg(not(target_os = "windows"))]
pub fn register_vcam_elevated() -> Result<String, String> {
    Err("Virtual camera registration is only supported on Windows.".into())
}

#[cfg(not(target_os = "windows"))]
pub fn unregister_vcam_elevated() -> Result<String, String> {
    Err("Virtual camera unregistration is only supported on Windows.".into())
}

#[cfg(not(target_os = "windows"))]
#[allow(dead_code)]
pub fn write_nv12_frame(_w: u32, _h: u32, _stride: u32, _nv12: &[u8], _ts: i64) -> Result<u64, String> {
    Err("Virtual camera is only supported on Windows.".into())
}

#[cfg(not(target_os = "windows"))]
#[allow(dead_code)]
pub fn write_bgra_frame(_w: u32, _h: u32, _stride: u32, _bgra: &[u8], _ts: i64) -> Result<u64, String> {
    Err("Virtual camera is only supported on Windows.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_layout_matches_cpp_protocol() {
        assert_eq!(std::mem::size_of::<VcamHeader>(), 64);
        assert_eq!(std::mem::offset_of!(VcamHeader, magic), 0);
        assert_eq!(std::mem::offset_of!(VcamHeader, version), 4);
        assert_eq!(std::mem::offset_of!(VcamHeader, width), 8);
        assert_eq!(std::mem::offset_of!(VcamHeader, height), 12);
        assert_eq!(std::mem::offset_of!(VcamHeader, stride), 16);
        assert_eq!(std::mem::offset_of!(VcamHeader, format), 20);
        assert_eq!(std::mem::offset_of!(VcamHeader, slot_capacity), 24);
        assert_eq!(std::mem::offset_of!(VcamHeader, active_slot), 28);
        assert_eq!(std::mem::offset_of!(VcamHeader, sequence), 32);
        assert_eq!(std::mem::offset_of!(VcamHeader, timestamp_100ns), 40);
        assert_eq!(std::mem::offset_of!(VcamHeader, updated_unix_ms), 48);
        assert_eq!(std::mem::offset_of!(VcamHeader, data_bytes), 56);
        assert_eq!(std::mem::offset_of!(VcamHeader, reserved), 60);
    }

    #[test]
    fn double_buffer_write_bumps_sequence_and_swaps_slots() {
        let mut backing = vec![0u8; VCAM_MAPPING_BYTES];
        let frame1 = vec![0x11u8; 4 * 4 * 3 / 2];
        let frame2 = vec![0x22u8; 4 * 4 * 3 / 2];

        let s1 = write_frame_to_buffer(&mut backing, 4, 4, 4, VCAM_FMT_NV12, &frame1, 1000, 5000).unwrap();
        assert_eq!(s1, 1);
        let hdr = unsafe { &*(backing.as_ptr() as *const VcamHeader) };
        assert_eq!(hdr.magic, VCAM_MAGIC);
        assert_eq!(hdr.version, VCAM_VERSION);
        assert_eq!(hdr.active_slot, 0);
        assert_eq!(hdr.sequence, 1);
        assert_eq!(hdr.data_bytes, frame1.len() as u32);
        assert_eq!(backing[VCAM_HEADER_BYTES], 0x11);

        let s2 = write_frame_to_buffer(&mut backing, 4, 4, 4, VCAM_FMT_NV12, &frame2, 2000, 5033).unwrap();
        assert_eq!(s2, 2);
        let hdr = unsafe { &*(backing.as_ptr() as *const VcamHeader) };
        assert_eq!(hdr.active_slot, 1);
        assert_eq!(hdr.sequence, 2);
        assert_eq!(hdr.timestamp_100ns, 2000);
        assert_eq!(hdr.updated_unix_ms, 5033);
        assert_eq!(backing[VCAM_HEADER_BYTES + VCAM_SLOT_BYTES], 0x22);
        // Slot 0 remains intact while slot 1 is active
        assert_eq!(backing[VCAM_HEADER_BYTES], 0x11);
    }

    #[test]
    fn rgba_to_nv12_matches_bt601_limited_range() {
        // 2x2 white
        let white = [255u8; 16];
        let mut nv12 = [0u8; 6];
        rgba_to_nv12(&white, 2, 2, &mut nv12).unwrap();
        assert_eq!(&nv12[..4], &[235, 235, 235, 235]);
        assert_eq!(&nv12[4..6], &[128, 128]);

        // 2x2 black
        let black = [0u8; 16];
        rgba_to_nv12(&black, 2, 2, &mut nv12).unwrap();
        assert_eq!(&nv12[..4], &[16, 16, 16, 16]);
        assert_eq!(&nv12[4..6], &[128, 128]);

        // Reject odd dimensions
        assert!(rgba_to_nv12(&white, 3, 2, &mut [0u8; 9]).is_err());
    }
}
