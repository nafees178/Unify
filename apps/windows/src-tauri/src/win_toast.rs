//! Pure-Win32 Start Menu AppUserModelID (AUMID) registration so native Windows 10/11
//! toast banners & Notification Center entries work even when running the portable ZIP
//! without an MSI/NSIS installer.
//!
//! Uses `IShellLinkW` + `IPropertyStore` (`PKEY_AppUserModel_ID`) + `IPersistFile` directly
//! via `windows-rs` COM — zero subprocesses, zero PowerShell flashes, user-scoped only.

pub const APP_USER_MODEL_ID: &str = "org.unify.desktop";

#[cfg(target_os = "windows")]
pub fn ensure_toast_shortcut() -> Result<std::path::PathBuf, String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::{GUID, HRESULT, PCWSTR};
    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;

    let appdata = std::env::var_os("APPDATA")
        .ok_or_else(|| "APPDATA environment variable not set".to_string())?;
    let lnk_path = std::path::PathBuf::from(appdata)
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join("Unify.lnk");
    let exe_path = std::env::current_exe().map_err(|e| e.to_string())?;

    // PKEY_AppUserModel_ID: {9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3}, pid 5
    const PKEY_APP_USER_MODEL_ID: PROPERTYKEY = PROPERTYKEY {
        fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3),
        pid: 5,
    };

    unsafe {
        // Bind the running process itself to our AUMID so Windows labels notifications "Unify"
        // instead of falling back to "Windows PowerShell".
        #[link(name = "shell32")]
        unsafe extern "system" {
            fn SetCurrentProcessExplicitAppUserModelID(app_id: *const u16) -> i32;
        }
        let app_id_w: Vec<u16> = APP_USER_MODEL_ID.encode_utf16().chain([0]).collect();
        let _ = SetCurrentProcessExplicitAppUserModelID(app_id_w.as_ptr());

        let init_hr: HRESULT = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let should_uninit = init_hr.is_ok();
        let res = (|| -> Result<(), String> {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| format!("CoCreateInstance(ShellLink) failed: {e}"))?;

            let exe_w: Vec<u16> = exe_path.as_os_str().encode_wide().chain([0]).collect();
            link.SetPath(PCWSTR(exe_w.as_ptr()))
                .map_err(|e| format!("SetPath failed: {e}"))?;
            if let Some(dir) = exe_path.parent() {
                let dir_w: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
                let _ = link.SetWorkingDirectory(PCWSTR(dir_w.as_ptr()));
            }
            let desc_w: Vec<u16> = "Unify Ecosystem".encode_utf16().chain([0]).collect();
            let _ = link.SetDescription(PCWSTR(desc_w.as_ptr()));

            use windows::core::Interface;
            let store: IPropertyStore = link
                .cast()
                .map_err(|e| format!("QueryInterface(IPropertyStore) failed: {e}"))?;
            let aumid_pv = PROPVARIANT::from(APP_USER_MODEL_ID);
            store
                .SetValue(&PKEY_APP_USER_MODEL_ID, &aumid_pv)
                .map_err(|e| format!("SetValue(AppUserModelID) failed: {e}"))?;
            store
                .Commit()
                .map_err(|e| format!("PropertyStore Commit failed: {e}"))?;

            if let Some(parent) = lnk_path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let lnk_w: Vec<u16> = lnk_path.as_os_str().encode_wide().chain([0]).collect();
            let file: IPersistFile = link
                .cast()
                .map_err(|e| format!("QueryInterface(IPersistFile) failed: {e}"))?;
            file.Save(PCWSTR(lnk_w.as_ptr()), true)
                .map_err(|e| format!("IPersistFile::Save failed: {e}"))?;
            Ok(())
        })();
        if should_uninit {
            CoUninitialize();
        }
        res?;
    }
    Ok(lnk_path)
}

#[cfg(not(target_os = "windows"))]
pub fn ensure_toast_shortcut() -> Result<std::path::PathBuf, String> {
    Err("Windows toast shortcut only supported on Windows".into())
}
