use std::fs::{self, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use sha2::{Digest, Sha256};
use unify_types::UnifyError;

use crate::{resolve_destination, verify_chunk, CollisionPolicy};

/// Disk-backed staged file writer supporting durable chunk resume and verified atomic commit (M01-T03).
pub struct StagedFileWriter {
    temp_path: PathBuf,
    total_bytes: u64,
    chunk_size: usize,
    written_chunks: Vec<bool>,
}

impl StagedFileWriter {
    pub fn create(
        staging_dir: &Path,
        transfer_id_hex: &str,
        item_id: u32,
        total_bytes: u64,
        chunk_size: usize,
    ) -> Result<Self, UnifyError> {
        fs::create_dir_all(staging_dir)
            .map_err(|e| UnifyError::TransientIo(format!("create staging dir failed: {e}")))?;
        let temp_path = staging_dir.join(format!("{transfer_id_hex}_{item_id}.part"));
        let file = OpenOptions::new()
            .create(true)
            .write(true)
            .read(true)
            .truncate(false)
            .open(&temp_path)
            .map_err(|e| UnifyError::TransientIo(format!("open staging file failed: {e}")))?;
        file.set_len(total_bytes)
            .map_err(|e| UnifyError::Quota(format!("reserve space failed: {e}")))?;

        let count = if total_bytes == 0 {
            0
        } else {
            total_bytes.div_ceil(chunk_size as u64) as usize
        };
        Ok(Self {
            temp_path,
            total_bytes,
            chunk_size,
            written_chunks: vec![false; count],
        })
    }

    pub fn write_verified_chunk(
        &mut self,
        chunk_index: u32,
        offset: u64,
        data: &[u8],
        expected_sha256: &[u8; 32],
    ) -> Result<(), UnifyError> {
        verify_chunk(data, expected_sha256)?;
        if offset.saturating_add(data.len() as u64) > self.total_bytes {
            return Err(UnifyError::InvalidArgument("chunk exceeds declared file size".into()));
        }
        let expected_idx = (offset / self.chunk_size as u64) as usize;
        if expected_idx != chunk_index as usize || expected_idx >= self.written_chunks.len() {
            return Err(UnifyError::InvalidArgument("chunk index/offset mismatch".into()));
        }
        let mut file = OpenOptions::new()
            .write(true)
            .open(&self.temp_path)
            .map_err(|e| UnifyError::TransientIo(format!("open temp for chunk failed: {e}")))?;
        file.seek(SeekFrom::Start(offset))
            .map_err(|e| UnifyError::TransientIo(format!("seek failed: {e}")))?;
        file.write_all(data)
            .map_err(|e| UnifyError::TransientIo(format!("write chunk failed: {e}")))?;
        file.sync_data()
            .map_err(|e| UnifyError::TransientIo(format!("sync_data failed: {e}")))?;
        self.written_chunks[expected_idx] = true;
        Ok(())
    }

    pub fn missing_chunks(&self) -> Vec<u32> {
        self.written_chunks
            .iter()
            .enumerate()
            .filter_map(|(i, done)| if !done { Some(i as u32) } else { None })
            .collect()
    }

    /// Verify every chunk was written and the whole-file SHA-256 matches, then commit.
    pub fn verify_and_commit(
        self,
        destination_root: &Path,
        relative_path: &str,
        expected_file_sha256: &[u8; 32],
        policy: CollisionPolicy,
    ) -> Result<Option<PathBuf>, UnifyError> {
        if !self.missing_chunks().is_empty() {
            return Err(UnifyError::IntegrityFailed("cannot commit with missing chunks".into()));
        }

        let mut file = OpenOptions::new()
            .read(true)
            .open(&self.temp_path)
            .map_err(|e| UnifyError::TransientIo(format!("open temp for verify failed: {e}")))?;
        let mut hasher = Sha256::new();
        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = file
                .read(&mut buf)
                .map_err(|e| UnifyError::TransientIo(format!("read verify failed: {e}")))?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
        drop(file);

        let actual: [u8; 32] = hasher.finalize().into();
        if &actual != expected_file_sha256 {
            return Err(UnifyError::IntegrityFailed("whole-file SHA-256 mismatch".into()));
        }

        let Some(final_path) = resolve_destination(destination_root, relative_path, policy)? else {
            let _ = fs::remove_file(&self.temp_path);
            return Ok(None);
        };
        if let Some(parent) = final_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| UnifyError::TransientIo(format!("create dest parent failed: {e}")))?;
        }
        fs::rename(&self.temp_path, &final_path)
            .map_err(|e| UnifyError::TransientIo(format!("atomic rename commit failed: {e}")))?;
        Ok(Some(final_path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sha256_bytes;

    #[test]
    fn staged_chunk_resume_and_commit() {
        let base = std::env::temp_dir().join(format!("unify_xfer_test_{}", std::process::id()));
        let staging = base.join("stage");
        let dest = base.join("dest");
        let _ = fs::remove_dir_all(&base);

        let c0 = b"hello world ";
        let c1 = b"from unify!";
        let mut whole = Vec::new();
        whole.extend_from_slice(c0);
        whole.extend_from_slice(c1);
        let whole_hash = sha256_bytes(&whole);

        let mut writer =
            StagedFileWriter::create(&staging, "tx1", 0, whole.len() as u64, c0.len()).unwrap();
        // Write chunk 1 first (out-of-order / resumed)
        writer
            .write_verified_chunk(1, c0.len() as u64, c1, &sha256_bytes(c1))
            .unwrap();
        assert_eq!(writer.missing_chunks(), vec![0]);

        // Reject corrupted chunk
        assert!(writer
            .write_verified_chunk(0, 0, b"bad!!!!!!!! ", &sha256_bytes(c0))
            .is_err());

        // Write chunk 0 and commit
        writer
            .write_verified_chunk(0, 0, c0, &sha256_bytes(c0))
            .unwrap();
        assert!(writer.missing_chunks().is_empty());

        let committed = writer
            .verify_and_commit(&dest, "notes/hello.txt", &whole_hash, CollisionPolicy::KeepBoth)
            .unwrap()
            .unwrap();
        assert_eq!(fs::read(&committed).unwrap(), whole);

        let _ = fs::remove_dir_all(&base);
    }
}
