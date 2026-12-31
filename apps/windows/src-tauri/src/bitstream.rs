//! H.264 Annex-B bitstream helpers.
//!
//! Adapted directly from `niposch/SecondScrn` (`crates/graphics/src/bitstream.rs`)
//! commit `b696529acbbee63832884865eff18857691852b1`, licensed under the MIT License
//! (Copyright (c) 2026 SecondScrn contributors).

/// Iterates NAL unit payloads (without start codes) in an Annex-B buffer.
pub fn nal_units(data: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut starts = Vec::new();
    let mut i = 0;
    while i + 3 <= data.len() {
        if data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 1 {
            starts.push(i + 3);
            i += 3;
        } else {
            i += 1;
        }
    }
    let ends: Vec<usize> = starts
        .iter()
        .skip(1)
        .map(|&s| {
            let mut e = s - 3;
            while e > 0 && data[e - 1] == 0 {
                e -= 1;
            }
            e
        })
        .chain(std::iter::once(data.len()))
        .collect();
    starts
        .into_iter()
        .zip(ends)
        .filter(|(s, e)| s < e)
        .map(move |(s, e)| &data[s..e])
}

#[inline]
fn h264_nal_type(nal: &[u8]) -> Option<u8> {
    nal.first().map(|b| b & 0x1f)
}

/// True if the access unit contains an H.264 IDR picture (NAL type 5).
pub fn is_h264_keyframe(au: &[u8]) -> bool {
    nal_units(au).filter_map(h264_nal_type).any(|t| t == 5)
}

/// True if the access unit carries both SPS (7) and PPS (8) so a decoder can start from it.
pub fn has_h264_parameter_sets(au: &[u8]) -> bool {
    let mut sps = false;
    let mut pps = false;
    for t in nal_units(au).filter_map(h264_nal_type) {
        if t == 7 {
            sps = true;
        } else if t == 8 {
            pps = true;
        }
    }
    sps && pps
}

/// Extracts Annex-B SPS (7) + PPS (8) bytes if present so they can be re-attached to any
/// subsequent IDR access unit that omits them.
pub fn extract_h264_parameter_sets(au: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    for nal in nal_units(au) {
        if matches!(h264_nal_type(nal), Some(7 | 8)) {
            out.extend_from_slice(&[0, 0, 0, 1]);
            out.extend_from_slice(nal);
        }
    }
    if out.is_empty() { None } else { Some(out) }
}

/// Removes H.264 access-unit delimiters (NAL type 9), which some decoders split erroneously.
pub fn strip_h264_delimiters(au: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(au.len());
    for n in nal_units(au).filter(|n| h264_nal_type(n) != Some(9)) {
        out.extend_from_slice(&[0, 0, 0, 1]);
        out.extend_from_slice(n);
    }
    out
}

/// Prepends cached Annex-B SPS/PPS parameter sets to any H.264 IDR frame that lacks them.
pub fn ensure_h264_parameter_sets(au: Vec<u8>, headers: &[u8]) -> Vec<u8> {
    if headers.is_empty() || !is_h264_keyframe(&au) || has_h264_parameter_sets(&au) {
        return au;
    }
    let mut out = Vec::with_capacity(headers.len() + au.len());
    out.extend_from_slice(headers);
    out.extend_from_slice(&au);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_aud_and_attaches_missing_sps_pps() {
        let headers = [0, 0, 0, 1, 0x67, 0x42, 0x00, 0x1f, 0, 0, 0, 1, 0x68, 0xce, 0x3c, 0x80];
        let idr_with_aud = [0, 0, 0, 1, 0x09, 0x10, 0, 0, 0, 1, 0x65, 0x88, 0x84];
        let cleaned = strip_h264_delimiters(&idr_with_aud);
        assert_eq!(cleaned, [0, 0, 0, 1, 0x65, 0x88, 0x84]);
        assert!(is_h264_keyframe(&cleaned));
        assert!(!has_h264_parameter_sets(&cleaned));
        let fixed = ensure_h264_parameter_sets(cleaned, &headers);
        assert!(has_h264_parameter_sets(&fixed));
        assert_eq!(extract_h264_parameter_sets(&fixed).unwrap(), headers);
    }
}
