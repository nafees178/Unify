//! Minimal Win32 native adapters invoked by `unify-win-agent` for M03 (clipboard write)
//! and M17 (opt-in local alert chime). No privileged APIs or undocumented hooks are used.

#[cfg(target_os = "windows")]
mod imp {
    use std::ffi::c_void;
    use std::ptr;

    const CF_UNICODETEXT: u32 = 13;
    const GMEM_MOVEABLE: u32 = 0x0002;
    const MB_ICONASTERISK: u32 = 0x0000_0040;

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
        fn SetClipboardData(u_format: u32, h_mem: *mut c_void) -> *mut c_void;
        fn MessageBeep(u_type: u32) -> i32;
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
}

#[cfg(not(target_os = "windows"))]
mod imp {
    pub fn write_clipboard_text(_text: &str) -> bool {
        false
    }

    pub fn play_alert_chime() -> bool {
        false
    }

    pub fn lock_workstation() -> bool {
        false
    }

    pub fn query_battery_status() -> Option<(u8, bool)> {
        None
    }
}

pub fn write_clipboard_text(text: &str) -> bool {
    imp::write_clipboard_text(text)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_query_returns_valid_percentage_when_present() {
        if let Some((pct, _charging)) = query_battery_status() {
            assert!(pct <= 100);
        }
    }
}
