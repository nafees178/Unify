use unify_protocol::{PROTOCOL_MAJOR, PROTOCOL_MINOR};

/// Return packed wire protocol version `(major << 16) | minor` across C ABI / JNI.
#[unsafe(no_mangle)]
pub extern "C" fn unify_protocol_version() -> u32 {
    (PROTOCOL_MAJOR << 16) | PROTOCOL_MINOR
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffi_version_matches_protocol() {
        assert_eq!(unify_protocol_version(), 0x0001_0000);
    }
}
