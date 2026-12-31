//! Windows DPAPI (`CryptProtectData` / `CryptUnprotectData`) helper for OS-backed secret
//! protection tied to the current Windows user account without custom key storage.

#[cfg(target_os = "windows")]
mod win32 {
    use std::ffi::c_void;

    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

    #[link(name = "crypt32")]
    unsafe extern "system" {
        fn CryptProtectData(
            p_data_in: *const DataBlob,
            sz_data_descr: *const u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
        fn CryptUnprotectData(
            p_data_in: *const DataBlob,
            ppsz_data_descr: *mut *mut u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LocalFree(h_mem: *mut c_void) -> *mut c_void;
    }

    pub fn protect(plaintext: &[u8]) -> Result<Vec<u8>, String> {
        let mut input = DataBlob {
            cb_data: plaintext.len() as u32,
            pb_data: plaintext.as_ptr() as *mut u8,
        };
        let mut output = DataBlob {
            cb_data: 0,
            pb_data: std::ptr::null_mut(),
        };
        let descr: Vec<u16> = "Unify\0".encode_utf16().collect();
        let ok = unsafe {
            CryptProtectData(
                &mut input,
                descr.as_ptr(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 || output.pb_data.is_null() {
            return Err("DPAPI CryptProtectData failed".into());
        }
        let bytes = unsafe { std::slice::from_raw_parts(output.pb_data, output.cb_data as usize) }.to_vec();
        unsafe { LocalFree(output.pb_data as *mut c_void) };
        Ok(bytes)
    }

    pub fn unprotect(ciphertext: &[u8]) -> Result<Vec<u8>, String> {
        let mut input = DataBlob {
            cb_data: ciphertext.len() as u32,
            pb_data: ciphertext.as_ptr() as *mut u8,
        };
        let mut output = DataBlob {
            cb_data: 0,
            pb_data: std::ptr::null_mut(),
        };
        let ok = unsafe {
            CryptUnprotectData(
                &mut input,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 || output.pb_data.is_null() {
            return Err("DPAPI CryptUnprotectData failed".into());
        }
        let bytes = unsafe { std::slice::from_raw_parts(output.pb_data, output.cb_data as usize) }.to_vec();
        unsafe { LocalFree(output.pb_data as *mut c_void) };
        Ok(bytes)
    }
}

#[allow(dead_code)]
pub fn protect_bytes(plaintext: &[u8]) -> Result<Vec<u8>, String> {
    #[cfg(target_os = "windows")]
    {
        win32::protect(plaintext)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = plaintext;
        Err("DPAPI is only available on Windows".into())
    }
}

#[allow(dead_code)]
pub fn unprotect_bytes(ciphertext: &[u8]) -> Result<Vec<u8>, String> {
    #[cfg(target_os = "windows")]
    {
        win32::unprotect(ciphertext)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = ciphertext;
        Err("DPAPI is only available on Windows".into())
    }
}

pub fn dpapi_available() -> bool {
    #[cfg(target_os = "windows")]
    {
        let probe = b"unify-dpapi-probe";
        protect_bytes(probe)
            .and_then(|ct| unprotect_bytes(&ct))
            .is_ok_and(|pt| pt == probe)
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "windows")]
    #[test]
    fn dpapi_round_trips_secret_bytes() {
        let secret = b"unify-local-identity-verification-key";
        let encrypted = protect_bytes(secret).expect("protect");
        assert_ne!(encrypted.as_slice(), secret);
        let decrypted = unprotect_bytes(&encrypted).expect("unprotect");
        assert_eq!(decrypted.as_slice(), secret);
    }
}
