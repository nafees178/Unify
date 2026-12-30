use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::Path;
use unify_types::UnifyError;

/// Per-member causal revision vector used by M09 two-way sync (§8 M09-T03).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevisionVector(pub BTreeMap<String, u64>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CausalRelation {
    Equal,
    Before,
    After,
    ConcurrentConflict,
}

impl RevisionVector {
    pub fn bump(&mut self, member_id: &str) {
        let entry = self.0.entry(member_id.to_string()).or_insert(0);
        *entry += 1;
    }

    pub fn compare(&self, other: &Self) -> CausalRelation {
        let mut self_greater = false;
        let mut other_greater = false;

        let keys: std::collections::BTreeSet<&String> =
            self.0.keys().chain(other.0.keys()).collect();
        for k in keys {
            let a = self.0.get(k).copied().unwrap_or(0);
            let b = other.0.get(k).copied().unwrap_or(0);
            if a > b {
                self_greater = true;
            } else if b > a {
                other_greater = true;
            }
        }

        match (self_greater, other_greater) {
            (false, false) => CausalRelation::Equal,
            (false, true) => CausalRelation::Before,
            (true, false) => CausalRelation::After,
            (true, true) => CausalRelation::ConcurrentConflict,
        }
    }
}

/// File entry used in M09 one-way copy/backup manifest reconciliation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncEntry {
    pub path_key: String,
    pub content_hash: [u8; 32],
    pub size_bytes: u64,
}

/// Compute non-destructive one-way backup actions: returns entries present or
/// changed in `source` relative to `target`. Never deletes target files (§8 M09-T01).
pub fn plan_one_way_copy(
    source: &BTreeMap<String, SyncEntry>,
    target: &BTreeMap<String, SyncEntry>,
) -> Vec<SyncEntry> {
    let mut actions = Vec::new();
    for (path, src) in source {
        match target.get(path) {
            Some(dst) if dst.content_hash == src.content_hash && dst.size_bytes == src.size_bytes => {}
            _ => actions.push(src.clone()),
        }
    }
    actions
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncReport {
    pub copied_files: usize,
    pub skipped_unchanged: usize,
    pub copied_bytes: u64,
}

fn hash_file(path: &Path) -> Result<([u8; 32], u64), UnifyError> {
    let mut file = fs::File::open(path)
        .map_err(|e| UnifyError::TransientIo(format!("open {} failed: {e}", path.display())))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| UnifyError::TransientIo(format!("read {} failed: {e}", path.display())))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        total += n as u64;
    }
    let digest = hasher.finalize();
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    Ok((out, total))
}

fn scan_dir_recursive(
    base: &Path,
    current: &Path,
    out: &mut BTreeMap<String, SyncEntry>,
) -> Result<(), UnifyError> {
    if !current.exists() {
        return Ok(());
    }
    for entry in fs::read_dir(current)
        .map_err(|e| UnifyError::TransientIo(format!("read_dir {} failed: {e}", current.display())))?
    {
        let entry = entry
            .map_err(|e| UnifyError::TransientIo(format!("dir entry failed: {e}")))?;
        let path = entry.path();
        if path.is_dir() {
            scan_dir_recursive(base, &path, out)?;
        } else if path.is_file() {
            let rel = path
                .strip_prefix(base)
                .map_err(|_| UnifyError::InvalidArgument("strip_prefix failed".into()))?;
            let path_key = rel.to_string_lossy().replace('\\', "/");
            let (content_hash, size_bytes) = hash_file(&path)?;
            out.insert(
                path_key.clone(),
                SyncEntry {
                    path_key,
                    content_hash,
                    size_bytes,
                },
            );
        }
    }
    Ok(())
}

/// Recursively scan a directory into a SHA-256 manifest map.
pub fn scan_directory(root: &Path) -> Result<BTreeMap<String, SyncEntry>, UnifyError> {
    let mut map = BTreeMap::new();
    scan_dir_recursive(root, root, &mut map)?;
    Ok(map)
}

/// Execute a real, non-destructive one-way filesystem sync from `src_root` to `dst_root`.
/// Copies only new or modified files and never deletes extra files present in `dst_root`.
pub fn execute_one_way_sync(src_root: &Path, dst_root: &Path) -> Result<SyncReport, UnifyError> {
    fs::create_dir_all(dst_root)
        .map_err(|e| UnifyError::TransientIo(format!("create_dir_all dst failed: {e}")))?;
    let src_map = scan_directory(src_root)?;
    let dst_map = scan_directory(dst_root)?;
    let to_copy = plan_one_way_copy(&src_map, &dst_map);

    let mut copied_bytes = 0u64;
    for entry in &to_copy {
        let src_path = src_root.join(&entry.path_key);
        let dst_path = dst_root.join(&entry.path_key);
        if let Some(parent) = dst_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| UnifyError::TransientIo(format!("mkdir parent failed: {e}")))?;
        }
        fs::copy(&src_path, &dst_path)
            .map_err(|e| UnifyError::TransientIo(format!("copy {} failed: {e}", entry.path_key)))?;
        copied_bytes += entry.size_bytes;
    }

    Ok(SyncReport {
        copied_files: to_copy.len(),
        skipped_unchanged: src_map.len().saturating_sub(to_copy.len()),
        copied_bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn causal_revision_conflict_detection() {
        let mut a = RevisionVector::default();
        a.bump("pc");
        let mut b = a.clone();
        assert_eq!(a.compare(&b), CausalRelation::Equal);

        b.bump("phone");
        assert_eq!(a.compare(&b), CausalRelation::Before);
        assert_eq!(b.compare(&a), CausalRelation::After);

        a.bump("pc");
        assert_eq!(a.compare(&b), CausalRelation::ConcurrentConflict);
    }

    #[test]
    fn one_way_copy_is_non_destructive_and_incremental() {
        let mut src = BTreeMap::new();
        let mut dst = BTreeMap::new();

        src.insert("a.txt".into(), SyncEntry { path_key: "a.txt".into(), content_hash: [1u8; 32], size_bytes: 10 });
        src.insert("b.txt".into(), SyncEntry { path_key: "b.txt".into(), content_hash: [2u8; 32], size_bytes: 20 });

        dst.insert("a.txt".into(), SyncEntry { path_key: "a.txt".into(), content_hash: [1u8; 32], size_bytes: 10 });
        dst.insert("old.txt".into(), SyncEntry { path_key: "old.txt".into(), content_hash: [9u8; 32], size_bytes: 5 });

        let plan = plan_one_way_copy(&src, &dst);
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0].path_key, "b.txt");
    }

    #[test]
    fn one_way_sync_copies_changes_and_preserves_target_files() {
        let base = std::env::temp_dir().join(format!("unify_sync_test_{}", std::process::id()));
        let src = base.join("src");
        let dst = base.join("dst");
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(src.join("nested")).unwrap();
        fs::create_dir_all(&dst).unwrap();

        fs::write(src.join("a.txt"), b"hello").unwrap();
        fs::write(src.join("nested").join("b.txt"), b"world!").unwrap();
        fs::write(dst.join("keep_me.txt"), b"never delete").unwrap();

        let r1 = execute_one_way_sync(&src, &dst).unwrap();
        assert_eq!(r1.copied_files, 2);
        assert_eq!(r1.skipped_unchanged, 0);
        assert!(dst.join("keep_me.txt").exists());
        assert_eq!(fs::read(dst.join("nested").join("b.txt")).unwrap(), b"world!");

        // Second run is incremental (0 copies, 2 skipped)
        let r2 = execute_one_way_sync(&src, &dst).unwrap();
        assert_eq!(r2.copied_files, 0);
        assert_eq!(r2.skipped_unchanged, 2);

        let _ = fs::remove_dir_all(&base);
    }
}
