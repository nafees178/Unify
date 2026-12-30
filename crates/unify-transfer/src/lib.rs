use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Component, Path, PathBuf};
use unify_types::{OperationId, UnifyError};

pub mod staging;

/// Default chunk size bounds per M01-T03 (256 KiB - 1 MiB).
pub const DEFAULT_CHUNK_SIZE: usize = 256 * 1024;
pub const MAX_CHUNK_SIZE: usize = 1024 * 1024;

/// Collision handling policy per M01-S02.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CollisionPolicy {
    Ask,
    KeepBoth,
    Skip,
    ReplaceExplicit,
}

/// Sanitize a relative transfer path and reject traversal, absolute paths,
/// Windows reserved device names, and trailing dots/spaces (M01-T02).
pub fn sanitize_relative_path(raw: &str) -> Result<PathBuf, UnifyError> {
    if raw.is_empty() || raw.contains('\0') {
        return Err(UnifyError::InvalidArgument("empty or null path".into()));
    }
    let normalized = raw.replace('\\', "/");
    let path = Path::new(&normalized);
    if path.is_absolute() {
        return Err(UnifyError::InvalidArgument("absolute path rejected".into()));
    }

    let mut clean = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Normal(seg) => {
                let s = seg.to_string_lossy();
                if s.chars().any(|c| c.is_control() || matches!(c, ':' | '<' | '>' | '"' | '|' | '?' | '*')) {
                    return Err(UnifyError::InvalidArgument("unsupported path characters".into()));
                }
                let trimmed = s.trim_end_matches(['.', ' ']);
                if trimmed.is_empty() {
                    return Err(UnifyError::InvalidArgument("invalid path segment".into()));
                }
                let stem = trimmed
                    .split('.')
                    .next()
                    .unwrap_or("")
                    .to_ascii_uppercase();
                const RESERVED: &[&str] = &[
                    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6",
                    "COM7", "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6",
                    "LPT7", "LPT8", "LPT9",
                ];
                if RESERVED.contains(&stem.as_str()) {
                    return Err(UnifyError::InvalidArgument(format!(
                        "reserved Windows device name rejected: {s}"
                    )));
                }
                clean.push(trimmed);
            }
            Component::CurDir => continue,
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(UnifyError::InvalidArgument(
                    "path traversal or root prefix rejected".into(),
                ));
            }
        }
    }

    if clean.as_os_str().is_empty() {
        return Err(UnifyError::InvalidArgument("sanitized path is empty".into()));
    }
    Ok(clean)
}

/// Compute SHA-256 digest of a byte slice (chunk or whole file).
pub fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    let digest = Sha256::digest(data);
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    out
}

/// Chunk metadata tracked for durable resume verification.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChunkCheckpoint {
    pub transfer_id: OperationId,
    pub item_id: u32,
    pub chunk_index: u32,
    pub offset: u64,
    pub bytes: u32,
    pub sha256: [u8; 32],
    pub durable: bool,
}

/// Calculate chunk count for a file of `total_bytes` given `chunk_size`.
pub fn chunk_count(total_bytes: u64, chunk_size: usize) -> Result<u32, UnifyError> {
    if chunk_size == 0 || chunk_size > MAX_CHUNK_SIZE {
        return Err(UnifyError::InvalidArgument("chunk size out of bounds".into()));
    }
    if total_bytes == 0 {
        return Ok(0);
    }
    u32::try_from(total_bytes.div_ceil(chunk_size as u64))
        .map_err(|_| UnifyError::Quota("too many file chunks".into()))
}

/// Verify a received chunk against its expected SHA-256 hash.
pub fn verify_chunk(data: &[u8], expected_sha256: &[u8; 32]) -> Result<(), UnifyError> {
    let actual = sha256_bytes(data);
    if &actual != expected_sha256 {
        return Err(UnifyError::IntegrityFailed("chunk SHA-256 mismatch".into()));
    }
    Ok(())
}

/// Resolve a safe destination path under `root`, optionally keeping both files on collision.
pub fn resolve_destination(
    root: &Path,
    relative: &str,
    policy: CollisionPolicy,
) -> Result<Option<PathBuf>, UnifyError> {
    let safe_rel = sanitize_relative_path(relative)?;
    let candidate = root.join(&safe_rel);
    if !candidate.exists() {
        return Ok(Some(candidate));
    }
    match policy {
        CollisionPolicy::Skip => Ok(None),
        CollisionPolicy::ReplaceExplicit => Ok(Some(candidate)),
        CollisionPolicy::Ask => Err(UnifyError::Conflict("destination file already exists".into())),
        CollisionPolicy::KeepBoth => {
            let parent = candidate.parent().unwrap_or(root);
            let stem = candidate
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "file".into());
            let ext = candidate
                .extension()
                .map(|e| format!(".{}", e.to_string_lossy()))
                .unwrap_or_default();
            for i in 1..10_000 {
                let alt = parent.join(format!("{stem} ({i}){ext}"));
                if !alt.exists() {
                    return Ok(Some(alt));
                }
            }
            Err(UnifyError::Quota("could not find free filename".into()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_sanitization_blocks_traversal_and_reserved_names() {
        assert!(sanitize_relative_path("docs/report.pdf").is_ok());
        assert!(sanitize_relative_path("../secret.txt").is_err());
        assert!(sanitize_relative_path("a/../../b").is_err());
        assert!(sanitize_relative_path("/etc/passwd").is_err());
        assert!(sanitize_relative_path("C:\\Windows\\System32").is_err());
        assert!(sanitize_relative_path("CON.txt").is_err());
        assert!(sanitize_relative_path("folder/NUL").is_err());
        assert!(sanitize_relative_path("document.txt:hidden").is_err());
    }

    #[test]
    fn chunk_math_and_integrity_check() {
        assert_eq!(chunk_count(0, DEFAULT_CHUNK_SIZE).unwrap(), 0);
        assert_eq!(chunk_count(1, DEFAULT_CHUNK_SIZE).unwrap(), 1);
        assert_eq!(
            chunk_count((DEFAULT_CHUNK_SIZE as u64) * 2 + 1, DEFAULT_CHUNK_SIZE).unwrap(),
            3
        );
        let payload = b"unify chunk payload";
        let hash = sha256_bytes(payload);
        assert!(verify_chunk(payload, &hash).is_ok());
        assert!(verify_chunk(b"corrupted", &hash).is_err());
    }
}
