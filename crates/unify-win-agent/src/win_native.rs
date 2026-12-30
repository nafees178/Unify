//! Minimal Win32 native adapters invoked by `unify-win-agent` for M03 (clipboard write)
//! and M17 (opt-in local alert chime). No privileged APIs or undocumented hooks are used.

#[cfg(target_os = "windows")]
mod imp {
    use std::ffi::c_void;
    use std::ptr;

    const CF_UNICODETEXT: u32 = 13;
    const GMEM_MOVEABLE: u32 = 0x0002;
    const MB_ICONASTERISK: u32 = 0x0000_0040;
    const INPUT_MOUSE: u32 = 0;
    const INPUT_KEYBOARD: u32 = 1;
    const MOUSEEVENTF_MOVE: u32 = 0x0001;
    const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
    const MOUSEEVENTF_LEFTUP: u32 = 0x0004;
    const MOUSEEVENTF_RIGHTDOWN: u32 = 0x0008;
    const MOUSEEVENTF_RIGHTUP: u32 = 0x0010;
    const KEYEVENTF_KEYUP: u32 = 0x0002;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct MouseInput {
        dx: i32,
        dy: i32,
        mouse_data: u32,
        dw_flags: u32,
        time: u32,
        dw_extra_info: usize,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct KeybdInput {
        w_vk: u16,
        w_scan: u16,
        dw_flags: u32,
        time: u32,
        dw_extra_info: usize,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    union InputUnion {
        mi: MouseInput,
        ki: KeybdInput,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Input {
        input_type: u32,
        data: InputUnion,
    }

    #[repr(C)]
    struct SystemPowerStatus {
        ac_line_status: u8,
        battery_flag: u8,
        battery_life_percent: u8,
        system_status_flag: u8,
        battery_life_time: u32,
        battery_full_life_time: u32,
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn OpenClipboard(h_wnd_new_owner: *mut c_void) -> i32;
        fn CloseClipboard() -> i32;
        fn EmptyClipboard() -> i32;
        fn GetClipboardData(u_format: u32) -> *mut c_void;
        fn SetClipboardData(u_format: u32, h_mem: *mut c_void) -> *mut c_void;
        fn MessageBeep(u_type: u32) -> i32;
        fn SendInput(c_inputs: u32, p_inputs: *const Input, cb_size: i32) -> u32;
        #[allow(dead_code)]
        fn LockWorkStation() -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalAlloc(u_flags: u32, dw_bytes: usize) -> *mut c_void;
        fn GlobalLock(h_mem: *mut c_void) -> *mut c_void;
        fn GlobalUnlock(h_mem: *mut c_void) -> i32;
        fn GetSystemPowerStatus(lp_system_power_status: *mut SystemPowerStatus) -> i32;
    }

    #[allow(dead_code)]
    pub fn read_clipboard_text() -> Option<String> {
        unsafe {
            if OpenClipboard(ptr::null_mut()) == 0 {
                return None;
            }
            let h_mem = GetClipboardData(CF_UNICODETEXT);
            if h_mem.is_null() {
                let _ = CloseClipboard();
                return None;
            }
            let ptr = GlobalLock(h_mem) as *const u16;
            if ptr.is_null() {
                let _ = CloseClipboard();
                return None;
            }
            let mut len = 0usize;
            while *ptr.add(len) != 0 && len < 262_144 {
                len += 1;
            }
            let slice = std::slice::from_raw_parts(ptr, len);
            let out = String::from_utf16_lossy(slice);
            let _ = GlobalUnlock(h_mem);
            let _ = CloseClipboard();
            Some(out)
        }
    }

    pub fn show_toast_notification(title: &str, body: &str) -> bool {
        let safe_title = super::escape_xml(title);
        let safe_body = super::escape_xml(body);
        // Fixed WinRT script reading only environment variables to prevent shell injection.
        const SCRIPT: &str = "\
[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null; \
[Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime] | Out-Null; \
$xml = New-Object Windows.Data.Xml.Dom.XmlDocument; \
$xml.LoadXml('<toast><visual><binding template=\"ToastGeneric\"><text>' + $env:UNIFY_TOAST_TITLE + '</text><text>' + $env:UNIFY_TOAST_BODY + '</text></binding></visual></toast>'); \
$toast = New-Object Windows.UI.Notifications.ToastNotification $xml; \
[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('Unify').Show($toast)";
        std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", SCRIPT])
            .env("UNIFY_TOAST_TITLE", safe_title)
            .env("UNIFY_TOAST_BODY", safe_body)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .is_ok()
    }

    pub fn write_clipboard_text(text: &str) -> bool {
        let mut utf16: Vec<u16> = text.encode_utf16().collect();
        utf16.push(0);
        let byte_len = utf16.len() * std::mem::size_of::<u16>();

        unsafe {
            if OpenClipboard(ptr::null_mut()) == 0 {
                return false;
            }
            let _ = EmptyClipboard();
            let h_mem = GlobalAlloc(GMEM_MOVEABLE, byte_len);
            if h_mem.is_null() {
                let _ = CloseClipboard();
                return false;
            }
            let dst = GlobalLock(h_mem) as *mut u16;
            if dst.is_null() {
                let _ = CloseClipboard();
                return false;
            }
            ptr::copy_nonoverlapping(utf16.as_ptr(), dst, utf16.len());
            let _ = GlobalUnlock(h_mem);
            let placed = SetClipboardData(CF_UNICODETEXT, h_mem);
            let _ = CloseClipboard();
            !placed.is_null()
        }
    }

    pub fn play_alert_chime() -> bool {
        unsafe { MessageBeep(MB_ICONASTERISK) != 0 }
    }

    #[allow(dead_code)]
    pub fn lock_workstation() -> bool {
        // M18 native lock only — never implements remote unlock.
        unsafe { LockWorkStation() != 0 }
    }

    pub fn query_battery_status() -> Option<(u8, bool)> {
        let mut sps = SystemPowerStatus {
            ac_line_status: 0,
            battery_flag: 0,
            battery_life_percent: 255,
            system_status_flag: 0,
            battery_life_time: 0,
            battery_full_life_time: 0,
        };
        if unsafe { GetSystemPowerStatus(&mut sps) } != 0 && sps.battery_life_percent <= 100 {
            Some((sps.battery_life_percent, sps.ac_line_status == 1))
        } else {
            None
        }
    }

    pub fn send_mouse_move(dx: i32, dy: i32) -> bool {
        let input = Input {
            input_type: INPUT_MOUSE,
            data: InputUnion {
                mi: MouseInput {
                    dx: dx.clamp(-200, 200),
                    dy: dy.clamp(-200, 200),
                    mouse_data: 0,
                    dw_flags: MOUSEEVENTF_MOVE,
                    time: 0,
                    dw_extra_info: 0,
                },
            },
        };
        unsafe { SendInput(1, &input, std::mem::size_of::<Input>() as i32) == 1 }
    }

    pub fn send_mouse_click(right: bool) -> bool {
        let (down, up) = if right {
            (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP)
        } else {
            (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP)
        };
        let inputs = [
            Input {
                input_type: INPUT_MOUSE,
                data: InputUnion {
                    mi: MouseInput { dx: 0, dy: 0, mouse_data: 0, dw_flags: down, time: 0, dw_extra_info: 0 },
                },
            },
            Input {
                input_type: INPUT_MOUSE,
                data: InputUnion {
                    mi: MouseInput { dx: 0, dy: 0, mouse_data: 0, dw_flags: up, time: 0, dw_extra_info: 0 },
                },
            },
        ];
        unsafe { SendInput(2, inputs.as_ptr(), std::mem::size_of::<Input>() as i32) == 2 }
    }

    pub fn send_virtual_key(vk: u16) -> bool {
        let inputs = [
            Input {
                input_type: INPUT_KEYBOARD,
                data: InputUnion {
                    ki: KeybdInput { w_vk: vk, w_scan: 0, dw_flags: 0, time: 0, dw_extra_info: 0 },
                },
            },
            Input {
                input_type: INPUT_KEYBOARD,
                data: InputUnion {
                    ki: KeybdInput { w_vk: vk, w_scan: 0, dw_flags: KEYEVENTF_KEYUP, time: 0, dw_extra_info: 0 },
                },
            },
        ];
        unsafe { SendInput(2, inputs.as_ptr(), std::mem::size_of::<Input>() as i32) == 2 }
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    pub fn write_clipboard_text(_text: &str) -> bool { false }
    #[allow(dead_code)]
    pub fn read_clipboard_text() -> Option<String> { None }
    pub fn show_toast_notification(_title: &str, _body: &str) -> bool { false }
    pub fn play_alert_chime() -> bool { false }
    pub fn lock_workstation() -> bool { false }
    pub fn query_battery_status() -> Option<(u8, bool)> { None }
    pub fn send_mouse_move(_dx: i32, _dy: i32) -> bool { false }
    pub fn send_mouse_click(_right: bool) -> bool { false }
    pub fn send_virtual_key(_vk: u16) -> bool { false }
}

pub fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars().take(512) {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

pub fn write_clipboard_text(text: &str) -> bool {
    imp::write_clipboard_text(text)
}

#[allow(dead_code)]
pub fn read_clipboard_text() -> Option<String> {
    imp::read_clipboard_text()
}

pub fn show_toast_notification(title: &str, body: &str) -> bool {
    imp::show_toast_notification(title, body)
}

pub fn play_alert_chime() -> bool {
    imp::play_alert_chime()
}

pub fn lock_workstation() -> bool {
    imp::lock_workstation()
}

pub fn query_battery_status() -> Option<(u8, bool)> {
    imp::query_battery_status()
}

pub fn send_mouse_move(dx: i32, dy: i32) -> bool {
    imp::send_mouse_move(dx, dy)
}

pub fn send_mouse_click(right: bool) -> bool {
    imp::send_mouse_click(right)
}

pub fn send_virtual_key(vk: u16) -> bool {
    imp::send_virtual_key(vk)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_query_returns_valid_percentage_when_present() {
        if let Some((pct, _charging)) = query_battery_status() {
            assert!(pct <= 100);
        }
    }

    #[test]
    fn escape_xml_neutralizes_tags_and_quotes() {
        let escaped = escape_xml("<script>\"a\" & 'b'</script>");
        assert!(!escaped.contains('<'));
        assert!(!escaped.contains('>'));
        assert!(escaped.contains("&lt;script&gt;"));
        assert!(escaped.contains("&amp;"));
        assert!(escaped.contains("&quot;a&quot;"));
        assert!(escaped.contains("&apos;b&apos;"));
    }
}
