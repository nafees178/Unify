use unify_protocol::{PROTOCOL_MAJOR, PROTOCOL_MINOR};

/// Return packed wire protocol version `(major << 16) | minor` across C ABI.
#[unsafe(no_mangle)]
pub extern "C" fn unify_protocol_version() -> u32 {
    (PROTOCOL_MAJOR << 16) | PROTOCOL_MINOR
}

/// JNI entry point matching `org.unify.bridge.UnifyCoreBridge.nativeProtocolVersion()`.
#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeProtocolVersion(
    _env: *mut std::ffi::c_void,
    _class: *mut std::ffi::c_void,
) -> i32 {
    unify_protocol_version() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffi_version_matches_protocol() {
        assert_eq!(unify_protocol_version(), 0x0001_0000);
    }
}
