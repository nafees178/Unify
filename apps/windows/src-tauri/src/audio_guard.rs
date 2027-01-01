//! Protects the user's real default playback device (speakers / headphones) from being
//! hijacked by virtual audio cable drivers such as VB-CABLE (`CABLE Input`) or SysVAD.
//!
//! Windows Core Audio requires a loopback render endpoint (`CABLE Input`) to feed a
//! signed virtual microphone (`CABLE Output`). Unfortunately installing VB-CABLE often
//! flips `eConsole` or `eCommunications` default playback to `CABLE Input`, silencing
//! normal audio or Discord/Zoom/Teams calls.
//!
//! This module detects that condition using `IMMDeviceEnumerator` and restores the real
//! physical speakers via `IPolicyConfig::SetDefaultEndpoint` — never touching the user's
//! intentional headset/speaker choice when it is already a real playback device.

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct DefaultAudioStatus {
    pub console_playback: Option<String>,
    pub comms_playback: Option<String>,
    pub console_hijacked: bool,
    pub comms_hijacked: bool,
    pub suggested_real_speaker: Option<String>,
    pub any_hijacked: bool,
    pub note: String,
}

pub fn is_virtual_cable_playback_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("vb-audio")
        || lower.contains("cable input")
        || lower.contains("cable in 16")
        || lower.contains("virtual audio driver")
        || lower.contains("voicemeeter")
}

fn is_physical_speaker_candidate(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    !is_virtual_cable_playback_name(&lower)
        && !lower.contains("steam streaming")
        && !lower.contains("oculus virtual")
        && !lower.contains("virtual desktop")
        && !lower.contains("nvidia broadcast")
}

#[cfg(target_os = "windows")]
mod platform {
    use super::*;
    use std::ffi::c_void;
    use std::ptr;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    #[repr(C)]
    struct PropertyKey {
        fmtid: Guid,
        pid: u32,
    }

    #[repr(C)]
    struct PropVariant {
        vt: u16,
        reserved1: u16,
        reserved2: u16,
        reserved3: u16,
        ptr: *mut u16,
        pad: usize,
    }

    const CLSCTX_ALL: u32 = 0x17;
    const COINIT_APARTMENTTHREADED: u32 = 0x2;
    const E_RENDER: i32 = 0;
    const E_CONSOLE: i32 = 0;
    const E_MULTIMEDIA: i32 = 1;
    const E_COMMUNICATIONS: i32 = 2;
    const DEVICE_STATE_ACTIVE: u32 = 0x1;
    const STGM_READ: u32 = 0;
    const VT_LPWSTR: u16 = 31;

    const CLSID_MM_DEVICE_ENUMERATOR: Guid = Guid {
        data1: 0xBCDE0395,
        data2: 0xE52F,
        data3: 0x467C,
        data4: [0x8E, 0x3D, 0xC4, 0x57, 0x92, 0x91, 0x69, 0x2E],
    };
    const IID_IMM_DEVICE_ENUMERATOR: Guid = Guid {
        data1: 0xA95664D2,
        data2: 0x9614,
        data3: 0x4F35,
        data4: [0xA7, 0x46, 0xDE, 0x8D, 0xB6, 0x36, 0x17, 0xE6],
    };
    const CLSID_POLICY_CONFIG_CLIENT: Guid = Guid {
        data1: 0x870AF99C,
        data2: 0x171D,
        data3: 0x4F9E,
        data4: [0xAF, 0x0D, 0xE6, 0x3D, 0xF4, 0x0C, 0x2B, 0xC9],
    };
    const IID_IPOLICY_CONFIG: Guid = Guid {
        data1: 0xF8679F50,
        data2: 0x850A,
        data3: 0x41CF,
        data4: [0x9C, 0x72, 0x43, 0x0F, 0x29, 0x02, 0x90, 0xC8],
    };
    // PKEY_Device_FriendlyName
    const PKEY_DEVICE_FRIENDLY_NAME: PropertyKey = PropertyKey {
        fmtid: Guid {
            data1: 0xA45C254E,
            data2: 0xDF1C,
            data3: 0x4EFD,
            data4: [0x80, 0x20, 0x67, 0xD1, 0x46, 0xA8, 0x50, 0xE0],
        },
        pid: 14,
    };

    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoInitializeEx(reserved: *mut c_void, co_init: u32) -> i32;
        fn CoUninitialize();
        fn CoCreateInstance(
            rclsid: *const Guid,
            outer: *mut c_void,
            cls_context: u32,
            riid: *const Guid,
            ppv: *mut *mut c_void,
        ) -> i32;
        fn CoTaskMemFree(pv: *mut c_void);
        fn PropVariantClear(pvar: *mut PropVariant) -> i32;
    }

    struct ComGuard(bool);
    impl ComGuard {
        fn init() -> Self {
            let hr = unsafe { CoInitializeEx(ptr::null_mut(), COINIT_APARTMENTTHREADED) };
            // S_OK (0) or S_FALSE (1) mean we own a matching CoUninitialize.
            Self(hr == 0 || hr == 1)
        }
    }
    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.0 {
                unsafe { CoUninitialize() };
            }
        }
    }

    unsafe fn vtbl_fn<T>(obj: *mut c_void, index: usize) -> T {
        unsafe {
            let vtbl = *(obj as *mut *mut usize);
            std::mem::transmute_copy(&*vtbl.add(index))
        }
    }

    unsafe fn release(obj: *mut c_void) {
        if !obj.is_null() {
            unsafe {
                let f: extern "system" fn(*mut c_void) -> u32 = vtbl_fn(obj, 2);
                let _ = f(obj);
            }
        }
    }

    unsafe fn wide_ptr_to_string(p: *const u16) -> String {
        if p.is_null() {
            return String::new();
        }
        unsafe {
            let mut len = 0usize;
            while *p.add(len) != 0 {
                len += 1;
            }
            String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
        }
    }

    unsafe fn device_id_and_name(dev: *mut c_void) -> Option<(String, String)> {
        unsafe {
            // IMMDevice: 0 QI, 1 AddRef, 2 Release, 3 Activate, 4 OpenPropertyStore, 5 GetId, 6 GetState
            let get_id: extern "system" fn(*mut c_void, *mut *mut u16) -> i32 = vtbl_fn(dev, 5);
            let mut id_ptr: *mut u16 = ptr::null_mut();
            if get_id(dev, &mut id_ptr) != 0 || id_ptr.is_null() {
                return None;
            }
            let id = wide_ptr_to_string(id_ptr);
            CoTaskMemFree(id_ptr as *mut c_void);

            let open_store: extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32 =
                vtbl_fn(dev, 4);
            let mut store: *mut c_void = ptr::null_mut();
            let mut name = String::new();
            if open_store(dev, STGM_READ, &mut store) == 0 && !store.is_null() {
                // IPropertyStore: 0 QI, 1 AddRef, 2 Release, 3 GetCount, 4 GetAt, 5 GetValue
                let get_val: extern "system" fn(*mut c_void, *const PropertyKey, *mut PropVariant) -> i32 =
                    vtbl_fn(store, 5);
                let mut pv: PropVariant = std::mem::zeroed();
                if get_val(store, &PKEY_DEVICE_FRIENDLY_NAME, &mut pv) == 0 {
                    if pv.vt == VT_LPWSTR && !pv.ptr.is_null() {
                        name = wide_ptr_to_string(pv.ptr);
                    }
                    let _ = PropVariantClear(&mut pv);
                }
                release(store);
            }
            Some((id, name))
        }
    }

    unsafe fn default_endpoint_name(enumerator: *mut c_void, role: i32) -> Option<(String, String)> {
        unsafe {
            // IMMDeviceEnumerator: 3 EnumAudioEndpoints, 4 GetDefaultAudioEndpoint
            let get_def: extern "system" fn(*mut c_void, i32, i32, *mut *mut c_void) -> i32 =
                vtbl_fn(enumerator, 4);
            let mut dev: *mut c_void = ptr::null_mut();
            if get_def(enumerator, E_RENDER, role, &mut dev) != 0 || dev.is_null() {
                return None;
            }
            let res = device_id_and_name(dev);
            release(dev);
            res
        }
    }

    unsafe fn list_active_render_endpoints(enumerator: *mut c_void) -> Vec<(String, String)> {
        unsafe {
            let enum_ep: extern "system" fn(*mut c_void, i32, u32, *mut *mut c_void) -> i32 =
                vtbl_fn(enumerator, 3);
            let mut col: *mut c_void = ptr::null_mut();
            if enum_ep(enumerator, E_RENDER, DEVICE_STATE_ACTIVE, &mut col) != 0 || col.is_null() {
                return Vec::new();
            }
            // IMMDeviceCollection: 3 GetCount, 4 Item
            let get_count: extern "system" fn(*mut c_void, *mut u32) -> i32 = vtbl_fn(col, 3);
            let get_item: extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32 =
                vtbl_fn(col, 4);
            let mut count = 0u32;
            let _ = get_count(col, &mut count);
            let mut out = Vec::with_capacity(count as usize);
            for i in 0..count {
                let mut dev: *mut c_void = ptr::null_mut();
                if get_item(col, i, &mut dev) == 0 && !dev.is_null() {
                    if let Some(pair) = device_id_and_name(dev) {
                        out.push(pair);
                    }
                    release(dev);
                }
            }
            release(col);
            out
        }
    }

    unsafe fn set_default_endpoint(device_id: &str, role: i32) -> Result<(), String> {
        unsafe {
            let mut policy: *mut c_void = ptr::null_mut();
            let hr = CoCreateInstance(
                &CLSID_POLICY_CONFIG_CLIENT,
                ptr::null_mut(),
                CLSCTX_ALL,
                &IID_IPOLICY_CONFIG,
                &mut policy,
            );
            if hr != 0 || policy.is_null() {
                return Err(format!("IPolicyConfig unavailable (0x{:08X})", hr as u32));
            }
            // IPolicyConfig::SetDefaultEndpoint is vtable slot 13
            let set_def: extern "system" fn(*mut c_void, *const u16, i32) -> i32 =
                vtbl_fn(policy, 13);
            let wide: Vec<u16> = device_id.encode_utf16().chain(std::iter::once(0)).collect();
            let hr = set_def(policy, wide.as_ptr(), role);
            release(policy);
            if hr == 0 {
                Ok(())
            } else {
                Err(format!("SetDefaultEndpoint failed (0x{:08X})", hr as u32))
            }
        }
    }

    fn pick_real_speaker<'a>(endpoints: &'a [(String, String)]) -> Option<&'a (String, String)> {
        endpoints
            .iter()
            .find(|(_, name)| is_physical_speaker_candidate(name) && !name.is_empty())
            .or_else(|| {
                endpoints
                    .iter()
                    .find(|(_, name)| !is_virtual_cable_playback_name(name) && !name.is_empty())
            })
    }

    pub fn get_status() -> DefaultAudioStatus {
        let _com = ComGuard::init();
        let mut enumerator: *mut c_void = ptr::null_mut();
        let hr = unsafe {
            CoCreateInstance(
                &CLSID_MM_DEVICE_ENUMERATOR,
                ptr::null_mut(),
                CLSCTX_ALL,
                &IID_IMM_DEVICE_ENUMERATOR,
                &mut enumerator,
            )
        };
        if hr != 0 || enumerator.is_null() {
            return DefaultAudioStatus {
                console_playback: None,
                comms_playback: None,
                console_hijacked: false,
                comms_hijacked: false,
                suggested_real_speaker: None,
                any_hijacked: false,
                note: "Could not inspect Windows audio endpoints.".into(),
            };
        }
        let console = unsafe { default_endpoint_name(enumerator, E_CONSOLE) };
        let comms = unsafe { default_endpoint_name(enumerator, E_COMMUNICATIONS) };
        let endpoints = unsafe { list_active_render_endpoints(enumerator) };
        unsafe { release(enumerator) };

        let console_name = console.as_ref().map(|(_, n)| n.clone());
        let comms_name = comms.as_ref().map(|(_, n)| n.clone());
        let console_hijacked = console_name
            .as_deref()
            .is_some_and(is_virtual_cable_playback_name);
        let comms_hijacked = comms_name
            .as_deref()
            .is_some_and(is_virtual_cable_playback_name);
        let suggested = pick_real_speaker(&endpoints).map(|(_, n)| n.clone());
        let any_hijacked = console_hijacked || comms_hijacked;
        let note = if any_hijacked {
            match suggested.as_deref() {
                Some(real) => format!(
                    "A virtual audio cable took over your default speaker output. Restore \"{real}\" so normal sound and calls play through your real speakers."
                ),
                None => "A virtual audio cable took over your default speaker output.".into(),
            }
        } else {
            "Your real speakers remain Windows' default playback device.".into()
        };

        DefaultAudioStatus {
            console_playback: console_name,
            comms_playback: comms_name,
            console_hijacked,
            comms_hijacked,
            suggested_real_speaker: suggested,
            any_hijacked,
            note,
        }
    }

    pub fn restore_if_hijacked() -> Result<DefaultAudioStatus, String> {
        let _com = ComGuard::init();
        let mut enumerator: *mut c_void = ptr::null_mut();
        let hr = unsafe {
            CoCreateInstance(
                &CLSID_MM_DEVICE_ENUMERATOR,
                ptr::null_mut(),
                CLSCTX_ALL,
                &IID_IMM_DEVICE_ENUMERATOR,
                &mut enumerator,
            )
        };
        if hr != 0 || enumerator.is_null() {
            return Err(format!("IMMDeviceEnumerator unavailable (0x{:08X})", hr as u32));
        }

        let console = unsafe { default_endpoint_name(enumerator, E_CONSOLE) };
        let comms = unsafe { default_endpoint_name(enumerator, E_COMMUNICATIONS) };
        let endpoints = unsafe { list_active_render_endpoints(enumerator) };
        unsafe { release(enumerator) };

        let console_hijacked = console
            .as_ref()
            .is_some_and(|(_, n)| is_virtual_cable_playback_name(n));
        let comms_hijacked = comms
            .as_ref()
            .is_some_and(|(_, n)| is_virtual_cable_playback_name(n));

        if console_hijacked || comms_hijacked {
            let (real_id, _real_name) = pick_real_speaker(&endpoints)
                .ok_or_else(|| "No physical speaker or headphones found to restore.".to_string())?;
            unsafe {
                if console_hijacked {
                    set_default_endpoint(real_id, E_CONSOLE)?;
                    set_default_endpoint(real_id, E_MULTIMEDIA)?;
                }
                if comms_hijacked {
                    set_default_endpoint(real_id, E_COMMUNICATIONS)?;
                }
            }
        }
        Ok(get_status())
    }
}

#[cfg(target_os = "windows")]
pub fn get_default_audio_status() -> DefaultAudioStatus {
    platform::get_status()
}

#[cfg(target_os = "windows")]
pub fn restore_real_speakers() -> Result<DefaultAudioStatus, String> {
    platform::restore_if_hijacked()
}

#[cfg(not(target_os = "windows"))]
pub fn get_default_audio_status() -> DefaultAudioStatus {
    DefaultAudioStatus {
        console_playback: None,
        comms_playback: None,
        console_hijacked: false,
        comms_hijacked: false,
        suggested_real_speaker: None,
        any_hijacked: false,
        note: "Windows Core Audio speaker guard is only supported on Windows.".into(),
    }
}

#[cfg(not(target_os = "windows"))]
pub fn restore_real_speakers() -> Result<DefaultAudioStatus, String> {
    Ok(get_default_audio_status())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_virtual_cable_names_without_false_positives() {
        assert!(is_virtual_cable_playback_name("CABLE Input (VB-Audio Virtual Cable)"));
        assert!(is_virtual_cable_playback_name("Speakers (VB-Audio Virtual Cable)"));
        assert!(is_virtual_cable_playback_name("CABLE In 16 Ch (VB-Audio Virtual Cable)"));
        assert!(is_virtual_cable_playback_name("Virtual Audio Driver"));
        assert!(!is_virtual_cable_playback_name("Speakers (Realtek(R) Audio)"));
        assert!(!is_virtual_cable_playback_name("Headphones (OnePlus Nord Buds 3 Pro)"));
    }

    #[test]
    fn filters_physical_speaker_candidates() {
        assert!(is_physical_speaker_candidate("Speakers (Realtek(R) Audio)"));
        assert!(!is_physical_speaker_candidate("CABLE Input (VB-Audio Virtual Cable)"));
        assert!(!is_physical_speaker_candidate("Speakers (Steam Streaming Speakers)"));
    }
}
