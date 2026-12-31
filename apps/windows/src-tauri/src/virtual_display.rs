//! Real Windows display enumeration & Virtual-Display-Driver (VDD) named-pipe adapter.
//!
//! Per ADR-0005, Unify prefers adopting the unmodified, MIT-licensed, SignPath-signed
//! `VirtualDrivers/Virtual-Display-Driver` package communicating over
//! `\\.\pipe\MTTVirtualDisplayPipe`. Unify never disables Driver Signature Enforcement,
//! Secure Boot, or HVCI, and never installs untrusted certificates.

use serde::Serialize;

pub const VDD_NAMED_PIPE: &str = r"\\.\pipe\MTTVirtualDisplayPipe";

#[derive(Debug, Clone, Serialize)]
pub struct DisplayInfo {
    pub id: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u32,
    pub x: i32,
    pub y: i32,
    pub primary: bool,
    pub is_virtual: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct VirtualDisplayStatus {
    pub driver_pipe_present: bool,
    pub pipe_path: String,
    pub status: String,
    pub displays: Vec<DisplayInfo>,
}

#[cfg(target_os = "windows")]
pub fn enumerate_displays() -> Vec<DisplayInfo> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DisplayDeviceW {
        cb: u32,
        device_name: [u16; 32],
        device_string: [u16; 128],
        state_flags: u32,
        device_id: [u16; 128],
        device_key: [u16; 128],
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DevModeW {
        dm_device_name: [u16; 32],
        dm_spec_version: u16,
        dm_driver_version: u16,
        dm_size: u16,
        dm_driver_extra: u16,
        dm_fields: u32,
        dm_position_x: i32,
        dm_position_y: i32,
        dm_display_orientation: u32,
        dm_display_fixed_output: u32,
        dm_color: i16,
        dm_duplex: i16,
        dm_y_resolution: i16,
        dm_tt_option: i16,
        dm_collate: i16,
        dm_form_name: [u16; 32],
        dm_log_pixels: u16,
        dm_bits_per_pel: u32,
        dm_pels_width: u32,
        dm_pels_height: u32,
        dm_display_flags: u32,
        dm_display_frequency: u32,
        dm_icm_method: u32,
        dm_icm_intent: u32,
        dm_media_type: u32,
        dm_dither_type: u32,
        dm_reserved1: u32,
        dm_reserved2: u32,
        dm_panning_width: u32,
        dm_panning_height: u32,
    }

    const DISPLAY_DEVICE_ATTACHED_TO_DESKTOP: u32 = 0x0000_0001;
    const DISPLAY_DEVICE_PRIMARY_DEVICE: u32 = 0x0000_0004;
    const ENUM_CURRENT_SETTINGS: u32 = u32::MAX;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn EnumDisplayDevicesW(
            lp_device: *const u16,
            i_dev_num: u32,
            lp_display_device: *mut DisplayDeviceW,
            dw_flags: u32,
        ) -> i32;
        fn EnumDisplaySettingsW(
            lpsz_device_name: *const u16,
            i_mode_num: u32,
            lp_dev_mode: *mut DevModeW,
        ) -> i32;
    }

    fn utf16_to_string(buf: &[u16]) -> String {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        OsString::from_wide(&buf[..len]).to_string_lossy().into_owned()
    }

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
        let lower = device_string.to_lowercase();
        let is_virtual = lower.contains("virtual")
            || lower.contains("idd")
            || lower.contains("mtt")
            || lower.contains("unify");
        out.push(DisplayInfo {
            id: (out.len() + 1).to_string(),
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
            primary: (dev.state_flags & DISPLAY_DEVICE_PRIMARY_DEVICE) != 0,
            is_virtual,
        });
    }
    out
}

#[cfg(not(target_os = "windows"))]
pub fn enumerate_displays() -> Vec<DisplayInfo> {
    Vec::new()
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

pub fn get_status() -> VirtualDisplayStatus {
    let pipe_present = probe_vdd_pipe();
    let displays = enumerate_displays();
    let status = if pipe_present {
        "detected".to_string()
    } else {
        "not_installed".to_string()
    };
    VirtualDisplayStatus {
        driver_pipe_present: pipe_present,
        pipe_path: VDD_NAMED_PIPE.to_string(),
        status,
        displays,
    }
}

/// Sends a documented control command string to the unmodified upstream
/// Virtual Display Driver named pipe (`\\.\pipe\MTTVirtualDisplayPipe`).
#[cfg(target_os = "windows")]
pub fn send_vdd_command(command: &str) -> Result<String, String> {
    use std::io::{Read, Write};
    if !probe_vdd_pipe() {
        return Err("Virtual Display Driver is not installed (named pipe unavailable). Install VirtualDrivers/Virtual-Display-Driver from Settings > System Components.".into());
    }
    let trimmed = command.trim();
    if trimmed.is_empty() || trimmed.len() > 256 {
        return Err("Invalid virtual display control command".into());
    }
    let mut pipe = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(VDD_NAMED_PIPE)
        .map_err(|e| format!("Failed to open Virtual Display Driver pipe: {e}"))?;
    pipe.write_all(trimmed.as_bytes())
        .map_err(|e| format!("Failed to send command to Virtual Display Driver: {e}"))?;
    let mut response = [0u8; 512];
    let n = pipe.read(&mut response).unwrap_or(0);
    Ok(String::from_utf8_lossy(&response[..n]).trim().to_string())
}

#[cfg(not(target_os = "windows"))]
pub fn send_vdd_command(_command: &str) -> Result<String, String> {
    Err("Virtual Display Driver control is only supported on Windows.".into())
}
