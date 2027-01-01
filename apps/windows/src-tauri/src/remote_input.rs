//! Real Windows remote input & Windows Ink stylus injection engine.
//!
//! - Remote Controller (M14): relative pointer move, left/right/middle click, drag, scroll,
//!   UTF-16 Unicode typing, common shortcuts, presentation controls, and release-all safety.
//! - Stylus Bridge (M22): maps normalized coordinates `(0..1, 0..1)` to any target display
//!   (including the virtual extended monitor) and injects pressure, tilt, hover, contact, and
//!   eraser via Win32 `CreateSyntheticPointerDevice(PT_PEN)` when available, with automatic
//!   pointer fallback.
//! - Never bypasses UAC secure desktop / Winlogon boundaries.

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU8, Ordering};

static INPUT_LEASE_EXPIRES_MS: AtomicI64 = AtomicI64::new(0);
static LEFT_HELD: AtomicBool = AtomicBool::new(false);
static RIGHT_HELD: AtomicBool = AtomicBool::new(false);
static PEN_DOWN: AtomicBool = AtomicBool::new(false);
// 0 = balanced (linear), 1 = soft (p^0.65), 2 = firm (p^1.5)
static PRESSURE_CURVE: AtomicU8 = AtomicU8::new(0);

pub fn set_pressure_curve(curve: &str) -> &'static str {
    let (code, name) = match curve {
        "soft" => (1, "soft"),
        "firm" => (2, "firm"),
        _ => (0, "balanced"),
    };
    PRESSURE_CURVE.store(code, Ordering::Release);
    name
}

pub fn apply_pressure_curve(raw: f32) -> f32 {
    let p = raw.clamp(0.0, 1.0);
    match PRESSURE_CURVE.load(Ordering::Acquire) {
        1 => p.powf(0.65),
        2 => p.powf(1.5),
        _ => p,
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct StylusSample {
    pub x: f32,
    pub y: f32,
    pub pressure: f32,
    pub tilt_x: i32,
    pub tilt_y: i32,
    pub hover: bool,
    pub eraser: bool,
    pub contact: bool,
    #[serde(default)]
    pub display_index: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct InputLeaseStatus {
    pub active: bool,
    pub expires_at_ms: i64,
    pub left_held: bool,
    pub right_held: bool,
    pub pen_down: bool,
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn grant_input_lease(duration_seconds: u64) -> InputLeaseStatus {
    let clamped = duration_seconds.clamp(10, 3600);
    let exp = now_ms() + (clamped as i64) * 1000;
    INPUT_LEASE_EXPIRES_MS.store(exp, Ordering::Release);
    lease_status()
}

pub fn revoke_input_lease() -> InputLeaseStatus {
    INPUT_LEASE_EXPIRES_MS.store(0, Ordering::Release);
    release_all_inputs();
    lease_status()
}

pub fn is_lease_active() -> bool {
    INPUT_LEASE_EXPIRES_MS.load(Ordering::Acquire) > now_ms()
}

pub fn lease_status() -> InputLeaseStatus {
    let exp = INPUT_LEASE_EXPIRES_MS.load(Ordering::Acquire);
    InputLeaseStatus {
        active: exp > now_ms(),
        expires_at_ms: exp,
        left_held: LEFT_HELD.load(Ordering::Acquire),
        right_held: RIGHT_HELD.load(Ordering::Acquire),
        pen_down: PEN_DOWN.load(Ordering::Acquire),
    }
}

#[cfg(target_os = "windows")]
mod win32 {
    use std::ffi::c_void;

    pub const INPUT_MOUSE: u32 = 0;
    pub const INPUT_KEYBOARD: u32 = 1;
    pub const KEYEVENTF_KEYUP: u32 = 0x0002;
    pub const KEYEVENTF_UNICODE: u32 = 0x0004;

    pub const MOUSEEVENTF_MOVE: u32 = 0x0001;
    pub const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
    pub const MOUSEEVENTF_LEFTUP: u32 = 0x0004;
    pub const MOUSEEVENTF_RIGHTDOWN: u32 = 0x0008;
    pub const MOUSEEVENTF_RIGHTUP: u32 = 0x0010;
    pub const MOUSEEVENTF_MIDDLEDOWN: u32 = 0x0020;
    pub const MOUSEEVENTF_MIDDLEUP: u32 = 0x0040;
    pub const MOUSEEVENTF_WHEEL: u32 = 0x0800;
    pub const MOUSEEVENTF_VIRTUALDESK: u32 = 0x4000;
    pub const MOUSEEVENTF_ABSOLUTE: u32 = 0x8000;

    pub const SM_XVIRTUALSCREEN: i32 = 76;
    pub const SM_YVIRTUALSCREEN: i32 = 77;
    pub const SM_CXVIRTUALSCREEN: i32 = 78;
    pub const SM_CYVIRTUALSCREEN: i32 = 79;

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct MouseInput {
        pub dx: i32,
        pub dy: i32,
        pub mouse_data: u32,
        pub dw_flags: u32,
        pub time: u32,
        pub dw_extra_info: usize,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct KeybdInput {
        pub w_vk: u16,
        pub w_scan: u16,
        pub dw_flags: u32,
        pub time: u32,
        pub dw_extra_info: usize,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub union InputUnion {
        pub mi: MouseInput,
        pub ki: KeybdInput,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct Input {
        pub input_type: u32,
        pub data: InputUnion,
    }

    // Synthetic Pen Injection structs (Windows 10 1809+ / Windows 11)
    pub const PT_PEN: u32 = 3;
    pub const POINTER_FEEDBACK_DEFAULT: u32 = 1;
    pub const POINTER_FLAG_INRANGE: u32 = 0x0000_0002;
    pub const POINTER_FLAG_INCONTACT: u32 = 0x0000_0004;
    pub const POINTER_FLAG_DOWN: u32 = 0x0001_0000;
    pub const POINTER_FLAG_UPDATE: u32 = 0x0002_0000;
    pub const POINTER_FLAG_UP: u32 = 0x0004_0000;
    pub const PEN_FLAG_INVERTED: u32 = 0x0000_0002;
    pub const PEN_FLAG_ERASER: u32 = 0x0000_0004;
    pub const PEN_MASK_PRESSURE: u32 = 0x0000_0001;
    pub const PEN_MASK_TILT_X: u32 = 0x0000_0004;
    pub const PEN_MASK_TILT_Y: u32 = 0x0000_0008;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct Point {
        pub x: i32,
        pub y: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct PointerInfo {
        pub pointer_type: u32,
        pub pointer_id: u32,
        pub frame_id: u32,
        pub pointer_flags: u32,
        pub source_device: *mut c_void,
        pub hwnd_target: *mut c_void,
        pub pt_pixel_location: Point,
        pub pt_himetric_location: Point,
        pub pt_pixel_location_raw: Point,
        pub pt_himetric_location_raw: Point,
        pub dw_time: u32,
        pub history_count: u32,
        pub input_data: i32,
        pub dw_key_states: u32,
        pub performance_count: u64,
        pub button_change_type: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct PointerPenInfo {
        pub pointer_info: PointerInfo,
        pub pen_flags: u32,
        pub pen_mask: u32,
        pub pressure: u32,
        pub rotation: u32,
        pub tilt_x: i32,
        pub tilt_y: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct PointerTypeInfo {
        pub pointer_type: u32,
        pub pen_info: PointerPenInfo,
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        pub fn SendInput(c_inputs: u32, p_inputs: *const Input, cb_size: i32) -> u32;
        pub fn GetSystemMetrics(n_index: i32) -> i32;
        pub fn CreateSyntheticPointerDevice(
            pointer_type: u32,
            max_count: u32,
            mode: u32,
        ) -> *mut c_void;
        pub fn InjectSyntheticPointerInput(
            device: *mut c_void,
            pointer_info: *const PointerTypeInfo,
            count: u32,
        ) -> i32;
    }

    pub fn send_mouse(dx: i32, dy: i32, mouse_data: u32, flags: u32) -> bool {
        let inp = Input {
            input_type: INPUT_MOUSE,
            data: InputUnion {
                mi: MouseInput {
                    dx,
                    dy,
                    mouse_data,
                    dw_flags: flags,
                    time: 0,
                    dw_extra_info: 0,
                },
            },
        };
        unsafe { SendInput(1, &inp, std::mem::size_of::<Input>() as i32) == 1 }
    }

    pub fn send_vk(vk: u16, up: bool) -> bool {
        let inp = Input {
            input_type: INPUT_KEYBOARD,
            data: InputUnion {
                ki: KeybdInput {
                    w_vk: vk,
                    w_scan: 0,
                    dw_flags: if up { KEYEVENTF_KEYUP } else { 0 },
                    time: 0,
                    dw_extra_info: 0,
                },
            },
        };
        unsafe { SendInput(1, &inp, std::mem::size_of::<Input>() as i32) == 1 }
    }

    pub fn tap_vk(vk: u16) -> bool {
        send_vk(vk, false) && send_vk(vk, true)
    }

    pub fn type_unicode(text: &str) -> bool {
        let units: Vec<u16> = text.encode_utf16().take(512).collect();
        let mut inputs = Vec::with_capacity(units.len() * 2);
        for u in units {
            inputs.push(Input {
                input_type: INPUT_KEYBOARD,
                data: InputUnion {
                    ki: KeybdInput {
                        w_vk: 0,
                        w_scan: u,
                        dw_flags: KEYEVENTF_UNICODE,
                        time: 0,
                        dw_extra_info: 0,
                    },
                },
            });
            inputs.push(Input {
                input_type: INPUT_KEYBOARD,
                data: InputUnion {
                    ki: KeybdInput {
                        w_vk: 0,
                        w_scan: u,
                        dw_flags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                        time: 0,
                        dw_extra_info: 0,
                    },
                },
            });
        }
        if inputs.is_empty() {
            return true;
        }
        unsafe {
            SendInput(
                inputs.len() as u32,
                inputs.as_ptr(),
                std::mem::size_of::<Input>() as i32,
            ) == inputs.len() as u32
        }
    }

    pub fn move_absolute_pixel(px: i32, py: i32, down: Option<bool>) -> bool {
        let vx = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
        let vy = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
        let vw = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) }.max(1);
        let vh = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) }.max(1);
        let nx = (((px - vx) as i64 * 65535) / vw as i64).clamp(0, 65535) as i32;
        let ny = (((py - vy) as i64 * 65535) / vh as i64).clamp(0, 65535) as i32;
        let mut flags = MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK;
        if let Some(is_down) = down {
            flags |= if is_down { MOUSEEVENTF_LEFTDOWN } else { MOUSEEVENTF_LEFTUP };
        }
        send_mouse(nx, ny, 0, flags)
    }

    pub fn try_inject_pen(px: i32, py: i32, sample: &super::StylusSample, was_down: bool) -> bool {
        use std::sync::Mutex;
        static PEN_DEVICE: Mutex<Option<usize>> = Mutex::new(None);
        let Ok(mut guard) = PEN_DEVICE.lock() else {
            return false;
        };
        if guard.is_none() {
            let handle = unsafe { CreateSyntheticPointerDevice(PT_PEN, 1, POINTER_FEEDBACK_DEFAULT) };
            if handle.is_null() {
                return false;
            }
            *guard = Some(handle as usize);
        }
        let dev = guard.unwrap() as *mut c_void;
        let mut flags = POINTER_FLAG_INRANGE;
        if sample.contact {
            flags |= POINTER_FLAG_INCONTACT;
            flags |= if was_down { POINTER_FLAG_UPDATE } else { POINTER_FLAG_DOWN };
        } else if was_down {
            flags |= POINTER_FLAG_UP;
        } else {
            flags |= POINTER_FLAG_UPDATE;
        }
        let pen_flags = if sample.eraser { PEN_FLAG_ERASER | PEN_FLAG_INVERTED } else { 0 };
        let info = PointerTypeInfo {
            pointer_type: PT_PEN,
            pen_info: PointerPenInfo {
                pointer_info: PointerInfo {
                    pointer_type: PT_PEN,
                    pointer_id: 1,
                    frame_id: 0,
                    pointer_flags: flags,
                    source_device: std::ptr::null_mut(),
                    hwnd_target: std::ptr::null_mut(),
                    pt_pixel_location: Point { x: px, y: py },
                    pt_himetric_location: Point { x: 0, y: 0 },
                    pt_pixel_location_raw: Point { x: px, y: py },
                    pt_himetric_location_raw: Point { x: 0, y: 0 },
                    dw_time: 0,
                    history_count: 1,
                    input_data: 0,
                    dw_key_states: 0,
                    performance_count: 0,
                    button_change_type: 0,
                },
                pen_flags,
                pen_mask: PEN_MASK_PRESSURE | PEN_MASK_TILT_X | PEN_MASK_TILT_Y,
                pressure: (super::apply_pressure_curve(sample.pressure) * 1024.0) as u32,
                rotation: 0,
                tilt_x: sample.tilt_x.clamp(-90, 90),
                tilt_y: sample.tilt_y.clamp(-90, 90),
            },
        };
        unsafe { InjectSyntheticPointerInput(dev, &info, 1) != 0 }
    }
}

pub fn release_all_inputs() {
    #[cfg(target_os = "windows")]
    {
        if LEFT_HELD.swap(false, Ordering::AcqRel) {
            win32::send_mouse(0, 0, 0, win32::MOUSEEVENTF_LEFTUP);
        }
        if RIGHT_HELD.swap(false, Ordering::AcqRel) {
            win32::send_mouse(0, 0, 0, win32::MOUSEEVENTF_RIGHTUP);
        }
        PEN_DOWN.store(false, Ordering::Release);
    }
}

fn named_vk(name: &str) -> Option<u16> {
    match name.to_ascii_lowercase().as_str() {
        "enter" | "return" => Some(0x0D),
        "esc" | "escape" => Some(0x1B),
        "space" => Some(0x20),
        "tab" => Some(0x09),
        "backspace" => Some(0x08),
        "delete" | "del" => Some(0x2E),
        "left" => Some(0x25),
        "up" => Some(0x26),
        "right" => Some(0x27),
        "down" => Some(0x28),
        "home" => Some(0x24),
        "end" => Some(0x23),
        "pgup" | "page_up" => Some(0x21),
        "pgdn" | "page_down" => Some(0x22),
        "f5" => Some(0x74),
        "ctrl" => Some(0x11),
        "alt" => Some(0x12),
        "shift" => Some(0x10),
        "win" | "meta" => Some(0x5B),
        s if s.len() == 1 => {
            let b = s.as_bytes()[0].to_ascii_uppercase();
            if b.is_ascii_alphanumeric() { Some(u16::from(b)) } else { None }
        }
        _ => None,
    }
}

pub fn execute_input_command(action: &str, dx: i32, dy: i32) -> Result<(), String> {
    if action == "release_all" {
        release_all_inputs();
        return Ok(());
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (action, dx, dy);
        return Err("Remote input injection is only supported on Windows.".into());
    }
    #[cfg(target_os = "windows")]
    {
        if !is_lease_active() {
            return Err("No active authorized input lease on this PC.".into());
        }
        let ok = match action {
            "move" => win32::send_mouse(dx.clamp(-400, 400), dy.clamp(-400, 400), 0, win32::MOUSEEVENTF_MOVE),
            "left_click" => {
                if dx != 0 || dy != 0 {
                    // Normalized coordinates (0..=1000) sent by the Android extended display viewer.
                    let nx = (dx.clamp(0, 1000) as f32) / 1000.0;
                    let ny = (dy.clamp(0, 1000) as f32) / 1000.0;
                    let displays = crate::virtual_display::enumerate_displays();
                    let target = displays
                        .iter()
                        .find(|d| d.is_vdd && !d.primary)
                        .or_else(|| displays.iter().find(|d| d.is_virtual && !d.primary))
                        .or_else(|| displays.iter().find(|d| d.primary))
                        .or_else(|| displays.first())
                        .ok_or_else(|| "No active display found for click mapping.".to_string())?;
                    let px = target.x + (nx * target.width.saturating_sub(1) as f32) as i32;
                    let py = target.y + (ny * target.height.saturating_sub(1) as f32) as i32;
                    win32::move_absolute_pixel(px, py, None)
                        && win32::send_mouse(0, 0, 0, win32::MOUSEEVENTF_LEFTDOWN)
                        && win32::send_mouse(0, 0, 0, win32::MOUSEEVENTF_LEFTUP)
                } else {
                    win32::send_mouse(0, 0, 0, win32::MOUSEEVENTF_LEFTDOWN)
                        && win32::send_mouse(0, 0, 0, win32::MOUSEEVENTF_LEFTUP)
                }
            }
            "right_click" => {
                if dx != 0 || dy != 0 {
                    let nx = (dx.clamp(0, 1000) as f32) / 1000.0;
                    let ny = (dy.clamp(0, 1000) as f32) / 1000.0;
                    let displays = crate::virtual_display::enumerate_displays();
                    let target = displays
                        .iter()
                        .find(|d| d.is_vdd && !d.primary)
                        .or_else(|| displays.iter().find(|d| d.is_virtual && !d.primary))
                        .or_else(|| displays.iter().find(|d| d.primary))
                        .or_else(|| displays.first())
                        .ok_or_else(|| "No active display found for right-click mapping.".to_string())?;
                    let px = target.x + (nx * target.width.saturating_sub(1) as f32) as i32;
                    let py = target.y + (ny * target.height.saturating_sub(1) as f32) as i32;
                    win32::move_absolute_pixel(px, py, None)
                        && win32::send_mouse(0, 0, 0, win32::MOUSEEVENTF_RIGHTDOWN)
                        && win32::send_mouse(0, 0, 0, win32::MOUSEEVENTF_RIGHTUP)
                } else {
                    win32::send_mouse(0, 0, 0, win32::MOUSEEVENTF_RIGHTDOWN)
                        && win32::send_mouse(0, 0, 0, win32::MOUSEEVENTF_RIGHTUP)
                }
            }
            "middle_click" => {
                win32::send_mouse(0, 0, 0, win32::MOUSEEVENTF_MIDDLEDOWN)
                    && win32::send_mouse(0, 0, 0, win32::MOUSEEVENTF_MIDDLEUP)
            }
            "left_down" => {
                LEFT_HELD.store(true, Ordering::Release);
                win32::send_mouse(0, 0, 0, win32::MOUSEEVENTF_LEFTDOWN)
            }
            "left_up" => {
                LEFT_HELD.store(false, Ordering::Release);
                win32::send_mouse(0, 0, 0, win32::MOUSEEVENTF_LEFTUP)
            }
            "right_down" => {
                RIGHT_HELD.store(true, Ordering::Release);
                win32::send_mouse(0, 0, 0, win32::MOUSEEVENTF_RIGHTDOWN)
            }
            "right_up" => {
                RIGHT_HELD.store(false, Ordering::Release);
                win32::send_mouse(0, 0, 0, win32::MOUSEEVENTF_RIGHTUP)
            }
            "scroll" => win32::send_mouse(0, 0, (dy.clamp(-600, 600)) as u32, win32::MOUSEEVENTF_WHEEL),
            "next_slide" => win32::tap_vk(0x27),
            "prev_slide" => win32::tap_vk(0x25),
            "start_show" => win32::tap_vk(0x74),
            "end_show" => win32::tap_vk(0x1B),
            s if s.starts_with("text:") => win32::type_unicode(&s[5..]),
            s if s.starts_with("key:") => named_vk(&s[4..]).is_some_and(win32::tap_vk),
            s if s.starts_with("combo:") => {
                let parts: Vec<u16> = s[6..].split('+').filter_map(named_vk).collect();
                if parts.is_empty() {
                    false
                } else {
                    let down_ok = parts.iter().all(|&vk| win32::send_vk(vk, false));
                    let up_ok = parts.iter().rev().all(|&vk| win32::send_vk(vk, true));
                    down_ok && up_ok
                }
            }
            s if s.starts_with("stylus:") => {
                let sample: StylusSample = serde_json::from_str(&s[7..])
                    .map_err(|e| format!("Invalid stylus sample: {e}"))?;
                return inject_stylus_sample(&sample);
            }
            other => return Err(format!("Unsupported input action: {other}")),
        };
        if ok { Ok(()) } else { Err("Windows rejected the input event (protected desktop or UIPI).".into()) }
    }
}

pub fn inject_stylus_sample(sample: &StylusSample) -> Result<(), String> {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = sample;
        return Err("Stylus injection is only supported on Windows.".into());
    }
    #[cfg(target_os = "windows")]
    {
        if !is_lease_active() {
            return Err("No active authorized stylus/input lease on this PC.".into());
        }
        let displays = crate::virtual_display::enumerate_displays();
        let target = displays
            .get(sample.display_index)
            .or_else(|| displays.iter().find(|d| d.is_vdd && !d.primary))
            .or_else(|| displays.first())
            .ok_or_else(|| "No active display found for stylus mapping.".to_string())?;
        let px = target.x + (sample.x.clamp(0.0, 1.0) * target.width as f32) as i32;
        let py = target.y + (sample.y.clamp(0.0, 1.0) * target.height as f32) as i32;
        let was_down = PEN_DOWN.swap(sample.contact, Ordering::AcqRel);
        if win32::try_inject_pen(px, py, sample, was_down) {
            return Ok(());
        }
        // Fallback to absolute mouse positioning when synthetic pen device is unavailable
        let btn = if sample.contact && !was_down {
            Some(true)
        } else if !sample.contact && was_down {
            Some(false)
        } else {
            None
        };
        if win32::move_absolute_pixel(px, py, btn) {
            Ok(())
        } else {
            Err("Windows rejected stylus/pointer fallback event.".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lease_expires_and_revokes_cleanly() {
        let s = grant_input_lease(30);
        assert!(s.active);
        let r = revoke_input_lease();
        assert!(!r.active);
        assert!(!is_lease_active());
    }

    #[test]
    fn stylus_pressure_curve_shapes_mid_values() {
        assert_eq!(set_pressure_curve("soft"), "soft");
        let soft = apply_pressure_curve(0.25);
        assert_eq!(set_pressure_curve("balanced"), "balanced");
        let bal = apply_pressure_curve(0.25);
        assert_eq!(set_pressure_curve("firm"), "firm");
        let firm = apply_pressure_curve(0.25);
        assert!(soft > bal && bal > firm);
        set_pressure_curve("balanced");
    }
}
