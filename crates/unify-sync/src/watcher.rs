//! Real OS-native debounced folder watcher powered by `notify-debouncer-mini`
//! (MIT OR Apache-2.0, wrapping `notify` CC0-1.0: `ReadDirectoryChangesW` on Windows,
//! `inotify` on Linux/Android). Replaces busy directory polling for M09 Folder Sync.

use notify_debouncer_mini::notify::{self, RecursiveMode};
use notify_debouncer_mini::{new_debouncer, DebounceEventResult, DebouncedEventBatch, Debouncer};
use std::path::{Path, PathBuf};
use std::time::Duration;
use unify_types::UnifyError;

pub struct FolderWatcher {
    _debouncer: Debouncer<notify::RecommendedWatcher>,
    pub root: PathBuf,
}

impl FolderWatcher {
    /// Starts watching `root` recursively and invokes `on_change` with deduplicated
    /// modified paths after `debounce_ms` of quiet time. Dropping `FolderWatcher`
    /// stops the OS watch cleanly.
    pub fn start<F>(root: &Path, debounce_ms: u64, mut on_change: F) -> Result<Self, UnifyError>
    where
        F: FnMut(Vec<PathBuf>) + Send + 'static,
    {
        if !root.is_dir() {
            return Err(UnifyError::NotFound(format!(
                "watch folder does not exist: {}",
                root.display()
            )));
        }
        let rescan_root = root.to_path_buf();
        let mut debouncer = new_debouncer(
            Duration::from_millis(debounce_ms.max(50)),
            move |result: DebounceEventResult| match result {
                Ok(DebouncedEventBatch::Events(events)) => {
                    let mut paths: Vec<PathBuf> =
                        events.into_iter().map(|ev| ev.path).collect();
                    paths.sort();
                    paths.dedup();
                    if !paths.is_empty() {
                        on_change(paths);
                    }
                }
                Ok(DebouncedEventBatch::Rescan) => {
                    on_change(vec![rescan_root.clone()]);
                }
                Ok(_) => {}
                Err(_) => {}
            },
        )
        .map_err(|e| UnifyError::TransientIo(format!("create folder watcher failed: {e}")))?;

        debouncer
            .watcher()
            .watch(root, RecursiveMode::Recursive)
            .map_err(|e| UnifyError::TransientIo(format!("watch {} failed: {e}", root.display())))?;

        Ok(Self {
            _debouncer: debouncer,
            root: root.to_path_buf(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn debounced_watcher_detects_created_and_modified_files() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (tx, rx) = mpsc::channel();
        let _watcher = FolderWatcher::start(dir.path(), 100, move |paths| {
            let _ = tx.send(paths);
        })
        .expect("start watcher");

        std::thread::sleep(Duration::from_millis(120));
        let file = dir.path().join("doc.txt");
        std::fs::write(&file, b"hello notify").expect("write");

        let received = rx.recv_timeout(Duration::from_secs(5)).expect("debounced event");
        assert!(
            received.iter().any(|p| p.file_name().and_then(|n| n.to_str()) == Some("doc.txt")),
            "expected doc.txt in {received:?}"
        );
    }
}
