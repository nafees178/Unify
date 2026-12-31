//! Real Windows display enumeration, CCD topology control & Virtual-Display-Driver (VDD)
//! named-pipe adapter targeting the verified unmodified MIT-licensed, SignPath-signed
//! `VirtualDrivers/Virtual-Display-Driver` (`MttVDD` 26.12.3, IddCx 1.11).
//!
//! Verified wire protocol from upstream `MttVDD/Driver.cpp` (26.12.3):
//!   - Named pipe: `\\.\pipe\MTTVirtualDisplayPipe` (PIPE_TYPE_MESSAGE)
//!   - Incoming commands: UTF-16LE (`wchar_t[]`) without requiring null termination
//!   - `GETSETTINGS` replies directly in UTF-16LE: `SETTINGS DEBUG=... LOG=...`
//!   - `PING`, `GETIDDCXFEATURES`, `RELOAD_DRIVER`, `SETDISPLAYCOUNT <N>` operate via pipe
//!     (note: `SendToPipe` replies require logging enabled; `GETSETTINGS` always replies)
//!   - Windows topology (Extend vs Internal) is applied deterministically via Win32
//!     `SetDisplayConfig(SDC_APPLY | SDC_TOPOLOGY_EXTEND / SDC_TOPOLOGY_INTERNAL)`.

use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};

pub const VDD_NAMED_PIPE: &str = r"\\.\pipe\MTTVirtualDisplayPipe";
pub const VDD_SETTINGS_XML: &str = r"C:\VirtualDisplayDriver\vdd_settings.xml";

static EXTENDED_SESSION_ACTIVE: AtomicBool = AtomicBool::new(false);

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
    use std::ffi::OsString;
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

    pub const SDC_APPLY: u32 = 0x0000_0080;
    pub const SDC_TOPOLOGY_INTERNAL: u32 = 0x0000_0001;
    pub const SDC_TOPOLOGY_EXTEND: u32 = 0x0000_0004;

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
            hwnd: *mut core::ffi::c_void,
            dw_flags: u32,
            l_param: *mut core::ffi::c_void,
        ) -> i32;
        pub fn SetDisplayConfig(
            num_path_array_elements: u32,
            path_array: *const core::ffi::c_void,
            num_mode_info_array_elements: u32,
            mode_info_array: *const core::ffi::c_void,
            flags: u32,
        ) -> i32;
    }

    pub fn utf16_to_string(buf: &[u16]) -> String {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        OsString::from_wide(&buf[..len])
            .to_string_lossy()
            .into_owned()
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
        let ok = unsafe { EnumDisplayDevicesW(std::ptr::null(), index, &mut dev, 0) };
        if ok == 0 {
            break;
        }
        index += 1;
        if (dev.state_flags & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP) == 0 {
            continue;
        }
        let mut mode: DevModeW = unsafe { std::mem::zeroed() };
        mode.dm_size = std::mem::size_of::<DevModeW>() as u16;
        let mode_ok = unsafe {
            EnumDisplaySettingsW(dev.device_name.as_ptr(), ENUM_CURRENT_SETTINGS, &mut mode)
        };
        if mode_ok == 0 {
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

/// Checks whether Windows currently knows about an installed `Root\MttVDD` display device.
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
        std::path::Path::new(VDD_NAMED_PIPE).exists()
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

/// Reads the installed MttVDD driver version from Win32 PnP/WMI via `reg`/PowerShell fallback.
/// Returns `None` if not installed.
#[cfg(target_os = "windows")]
pub fn detect_vdd_version() -> Option<String> {
    let output = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "(Get-CimInstance Win32_VideoController | Where-Object { $_.PNPDeviceID -like '*MTTVDD*' -or $_.Name -eq 'Virtual Display Driver' } | Select-Object -First 1 -ExpandProperty DriverVersion)",
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let ver = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if ver.is_empty() { None } else { Some(ver) }
}

#[cfg(not(target_os = "windows"))]
pub fn detect_vdd_version() -> Option<String> {
    None
}

/// Sends a command encoded as UTF-16LE (`wchar_t[]`) to `\\.\pipe\MTTVirtualDisplayPipe`,
/// matching upstream `VirtualDrivers/Virtual-Display-Driver` 26.12.3 `HandleClient`.
#[cfg(target_os = "windows")]
pub fn send_vdd_command(command: &str) -> Result<String, String> {
    use std::io::{Read, Write};
    if !probe_vdd_pipe() {
        return Err(
            "Virtual Display Driver is not installed (named pipe unavailable). Open Settings > System Components to install it."
                .into(),
        );
    }
    let trimmed = command.trim();
    if trimmed.is_empty() || trimmed.len() > 120 {
        return Err("Invalid virtual display control command".into());
    }
    let expect_utf16_reply = trimmed.eq_ignore_ascii_case("GETSETTINGS");
    let expect_utf8_reply = trimmed.eq_ignore_ascii_case("PING")
        || trimmed.eq_ignore_ascii_case("GETIDDCXFEATURES")
        || trimmed.to_ascii_uppercase().starts_with("SETREENCODECOUNT ");

    let mut pipe = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(VDD_NAMED_PIPE)
        .map_err(|e| format!("Failed to open Virtual Display Driver pipe: {e}"))?;

    // Upstream MttVDD Driver.cpp reads wchar_t buffer[128] (UTF-16LE).
    let mut utf16_bytes = Vec::with_capacity(trimmed.len() * 2);
    for unit in trimmed.encode_utf16() {
        utf16_bytes.extend_from_slice(&unit.to_le_bytes());
    }
    pipe.write_all(&utf16_bytes)
        .map_err(|e| format!("Failed to write UTF-16LE command to VDD pipe: {e}"))?;
    pipe.flush().ok();

    if expect_utf16_reply || expect_utf8_reply {
        let mut buf = [0u8; 512];
        let n = pipe.read(&mut buf).unwrap_or(0);
        if n == 0 {
            return Ok(String::new());
        }
        if expect_utf16_reply && n >= 2 {
            let units: Vec<u16> = buf[..n - (n % 2)]
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .take_while(|&u| u != 0)
                .collect();
            return Ok(String::from_utf16_lossy(&units).trim().to_string());
        }
        return Ok(String::from_utf8_lossy(&buf[..n]).trim().to_string());
    }

    Ok("ok".into())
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
        driver_version: if pipe_present { detect_vdd_version() } else { None },
        pipe_path: VDD_NAMED_PIPE.to_string(),
        status,
        extended_active: EXTENDED_SESSION_ACTIVE.load(Ordering::Acquire)
            || displays.iter().any(|d| d.is_vdd && !d.primary),
        displays,
        virtual_monitor_available,
    }
}

/// Ensures the requested resolution/refresh rate exists in `vdd_settings.xml` (best-effort)
/// and reloads the driver only if needed.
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
    let needle = format!("<width>{width}</width>");
    let needle_h = format!("<height>{height}</height>");
    if xml.contains(&needle) && xml.contains(&needle_h) {
        return Ok(());
    }
    let snippet = format!(
        "        <resolution>\n            <width>{width}</width>\n            <height>{height}</height>\n            <refresh_rate>{refresh_hz}</refresh_rate>\n        </resolution>\n    </resolutions>"
    );
    let updated = xml.replace("</resolutions>", &snippet);
    if updated != xml && std::fs::write(path, updated).is_ok() {
        let _ = send_vdd_command("RELOAD_DRIVER");
        std::thread::sleep(std::time::Duration::from_millis(800));
    }
    Ok(())
}

/// Activates an independent extended virtual monitor using `MttVDD` + Win32 `SetDisplayConfig`.
/// Returns the active virtual `DisplayInfo` so capture targets the exact extended monitor.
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

    // Best-effort custom mode registration if not already listed
    let _ = ensure_custom_mode(width, height, refresh_hz);

    // Ensure at least 1 virtual monitor exists (safe if already active)
    if !enumerate_displays().iter().any(|d| d.is_vdd && !d.primary) {
        let _ = send_vdd_command("SETDISPLAYCOUNT 1");
        std::thread::sleep(std::time::Duration::from_millis(600));
        // Switch Windows from Duplicate/Internal to true Extend topology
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
        std::thread::sleep(std::time::Duration::from_millis(1200));
    }

    // Locate the newly attached non-primary virtual monitor
    let displays = enumerate_displays();
    let vdisp = displays
        .iter()
        .find(|d| d.is_vdd && !d.primary)
        .or_else(|| displays.iter().find(|d| d.is_virtual && !d.primary))
        .cloned()
        .ok_or_else(|| {
            "Windows switched to Extend mode, but no independent virtual monitor appeared yet. Verify Virtual Display Driver in Settings > System Components."
                .to_string()
        })?;

    // Apply requested mode (resolution / refresh / orientation) safely
    let _ = configure_display_mode(&vdisp.device_name, width, height, refresh_hz, orientation);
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
        // Fallback: retry without forcing orientation/refresh
        let mut fallback: DevModeW = unsafe { std::mem::zeroed() };
        fallback.dm_size = std::mem::size_of::<DevModeW>() as u16;
        unsafe {
            EnumDisplaySettingsW(name_w.as_ptr(), ENUM_CURRENT_SETTINGS, &mut fallback);
        }
        fallback.dm_pels_width = width;
        fallback.dm_pels_height = height;
        fallback.dm_fields = DM_PELSWIDTH | DM_PELSHEIGHT;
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
            Err(format!("Display mode change returned {rc} (fallback {rc2})"))
        }
    }
}

/// Safely restores Windows to the internal primary display when an extended display
/// session ends or recovers from an unexpected disconnect. Never removes physical monitors.
#[cfg(target_os = "windows")]
pub fn deactivate_extended_display() -> Result<(), String> {
    use win32::*;
    EXTENDED_SESSION_ACTIVE.store(false, Ordering::Release);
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
        return Err(format!("SetDisplayConfig(INTERNAL) returned {rc}"));
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn deactivate_extended_display() -> Result<(), String> {
    Ok(())
}
