pub mod watcher;
pub use watcher::FolderWatcher;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use unify_transfer::sanitize_relative_path;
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
    pub conflict_copies: usize,
}

pub fn hash_file(path: &Path) -> Result<([u8; 32], u64), UnifyError> {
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

fn is_link(metadata: &fs::Metadata) -> bool {
    if metadata.file_type().is_symlink() { return true; }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 { return true; }
    }
    false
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
        let metadata = fs::symlink_metadata(&path).map_err(|e| UnifyError::TransientIo(e.to_string()))?;
        if is_link(&metadata) { continue; }
        if metadata.is_dir() {
            scan_dir_recursive(base, &path, out)?;
        } else if metadata.is_file() {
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

fn safe_destination_parent(root: &Path, relative: &Path) -> Result<PathBuf, UnifyError> {
    let mut parent = root.to_path_buf();
    if let Some(relative_parent) = relative.parent() {
        for component in relative_parent.components() {
            parent.push(component.as_os_str());
            match fs::symlink_metadata(&parent) {
                Ok(metadata) if !is_link(&metadata) && metadata.is_dir() => {}
                Ok(_) => return Err(UnifyError::Conflict("backup destination parent is not a regular folder".into())),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    fs::create_dir(&parent).map_err(|e| UnifyError::TransientIo(e.to_string()))?;
                }
                Err(error) => return Err(UnifyError::TransientIo(error.to_string())),
            }
        }
    }
    let resolved = parent.canonicalize().map_err(|e| UnifyError::TransientIo(e.to_string()))?;
    if !resolved.starts_with(root) { return Err(UnifyError::PermissionRequired("backup destination escaped selected folder".into())); }
    Ok(resolved)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyOutcome { Unchanged, Copied, ConflictCopy }

fn destination_path(destination_root: &Path, entry: &SyncEntry) -> Result<PathBuf, UnifyError> {
    let relative = sanitize_relative_path(&entry.path_key)?;
    if relative.to_string_lossy().replace('\\', "/") != entry.path_key { return Err(UnifyError::InvalidArgument("filename changes during path sanitization".into())); }
    let root = destination_root.canonicalize().map_err(|e| UnifyError::TransientIo(e.to_string()))?;
    let parent = safe_destination_parent(&root, &relative)?;
    Ok(parent.join(relative.file_name().ok_or_else(|| UnifyError::InvalidArgument("invalid backup filename".into()))?))
}

fn candidate_path(original: &Path, entry: &SyncEntry, index: usize) -> PathBuf {
    if index == 0 { return original.to_path_buf(); }
    let signature: String = entry.content_hash[..8].iter().map(|byte| format!("{byte:02x}")).collect();
    let stem = original.file_stem().unwrap_or_default().to_string_lossy();
    let extension = original.extension().map(|ext| format!(".{}", ext.to_string_lossy())).unwrap_or_default();
    let name = if index == 1 { format!("{stem} (conflict {signature}){extension}") } else { format!("{stem} (conflict {signature}-{index}){extension}") };
    original.with_file_name(name)
}

pub fn matching_destination(destination_root: &Path, entry: &SyncEntry) -> Result<Option<PathBuf>, UnifyError> {
    let original = destination_path(destination_root, entry)?;
    for index in 0..10_000 {
        let target = candidate_path(&original, entry, index);
        match fs::symlink_metadata(&target) {
            Ok(metadata) if !is_link(&metadata) && metadata.is_file() && hash_file(&target)? == (entry.content_hash, entry.size_bytes) => return Ok(Some(target)),
            Ok(_) => continue,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(UnifyError::TransientIo(error.to_string())),
        }
    }
    Err(UnifyError::Quota("too many backup conflict copies".into()))
}

/// Verify the staged bytes and publish without replacing an existing destination.
/// A deterministic conflict copy also makes subsequent runs incremental.
pub fn copy_verified_into_folder(source: &Path, destination_root: &Path, entry: &SyncEntry) -> Result<(CopyOutcome, PathBuf), UnifyError> {
    let original = destination_path(destination_root, entry)?;
    let parent = original.parent().ok_or_else(|| UnifyError::InvalidArgument("invalid backup destination".into()))?;
    let mut staged = None;
    for index in 0..10_000 {
        let target = candidate_path(&original, entry, index);
        match fs::symlink_metadata(&target) {
            Ok(metadata) => {
                if !is_link(&metadata) && metadata.is_file() && hash_file(&target)? == (entry.content_hash, entry.size_bytes) { return Ok((CopyOutcome::Unchanged, target)); }
                continue;
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(UnifyError::TransientIo(error.to_string())),
        }
        if staged.is_none() {
            let mut temp = tempfile::NamedTempFile::new_in(&parent).map_err(|e| UnifyError::TransientIo(e.to_string()))?;
            let mut input = fs::File::open(source).map_err(|e| UnifyError::TransientIo(e.to_string()))?;
            std::io::copy(&mut input, &mut temp).map_err(|e| UnifyError::TransientIo(e.to_string()))?;
            temp.flush().map_err(|e| UnifyError::TransientIo(e.to_string()))?;
            temp.as_file().sync_all().map_err(|e| UnifyError::TransientIo(e.to_string()))?;
            if hash_file(temp.path())? != (entry.content_hash, entry.size_bytes) { return Err(UnifyError::IntegrityFailed("source changed during backup".into())); }
            staged = Some(temp);
        }
        match staged.take().expect("backup staged").persist_noclobber(&target) {
            Ok(_) => return Ok((if index == 0 { CopyOutcome::Copied } else { CopyOutcome::ConflictCopy }, target)),
            Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => { staged = Some(error.file); }
            Err(error) => return Err(UnifyError::TransientIo(error.error.to_string())),
        }
    }
    Err(UnifyError::Quota("too many backup conflict copies".into()))
}

/// Execute a real, non-destructive one-way filesystem sync from `src_root` to `dst_root`.
/// Copies only new or modified files and never deletes extra files present in `dst_root`.
pub fn execute_one_way_sync(src_root: &Path, dst_root: &Path) -> Result<SyncReport, UnifyError> {
    fs::create_dir_all(dst_root)
        .map_err(|e| UnifyError::TransientIo(format!("create_dir_all dst failed: {e}")))?;
    let src_root = src_root.canonicalize().map_err(|e| UnifyError::TransientIo(e.to_string()))?;
    let dst_root = dst_root.canonicalize().map_err(|e| UnifyError::TransientIo(e.to_string()))?;
    if src_root.starts_with(&dst_root) || dst_root.starts_with(&src_root) { return Err(UnifyError::InvalidArgument("source and destination folders must not overlap".into())); }
    let src_map = scan_directory(&src_root)?;
    let dst_map = scan_directory(&dst_root)?;
    let to_copy = plan_one_way_copy(&src_map, &dst_map);

    let mut report = SyncReport { skipped_unchanged: src_map.len().saturating_sub(to_copy.len()), ..Default::default() };
    for entry in &to_copy {
        let src_path = src_root.join(&entry.path_key);
        match copy_verified_into_folder(&src_path, &dst_root, entry)?.0 {
            CopyOutcome::Unchanged => report.skipped_unchanged += 1,
            outcome => {
                report.copied_files += 1;
                report.copied_bytes += entry.size_bytes;
                if outcome == CopyOutcome::ConflictCopy { report.conflict_copies += 1; }
            }
        }
    }

    Ok(report)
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

        // Both versions survive a destination conflict and the next run is incremental.
        fs::write(src.join("a.txt"), b"modified source").unwrap();
        fs::write(dst.join("a.txt"), b"modified destination").unwrap();
        let r3 = execute_one_way_sync(&src, &dst).unwrap();
        assert_eq!(r3.copied_files, 1);
        assert_eq!(r3.conflict_copies, 1);
        assert_eq!(fs::read(dst.join("a.txt")).unwrap(), b"modified destination");
        let conflicts = scan_directory(&dst).unwrap();
        let conflict = conflicts.keys().find(|path| path.starts_with("a (conflict ")).unwrap();
        assert_eq!(fs::read(dst.join(conflict)).unwrap(), b"modified source");
        assert_eq!(execute_one_way_sync(&src, &dst).unwrap().copied_files, 0);
        assert!(execute_one_way_sync(&src, &src).is_err());

        let _ = fs::remove_dir_all(&base);
    }
}
