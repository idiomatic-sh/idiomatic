//! Cross-process and cross-thread OS-kernel exclusive lock guard for atomic warm-cache publication.

use super::errors::CacheError;
use std::fs::{self, File, OpenOptions};
use std::path::Path;

/// Best-effort file removal without anonymous result discard.
pub(super) fn remove_file_quiet(path: &Path) {
    if fs::remove_file(path).is_err() {
        // File already removed or inaccessible during cleanup.
    }
}

/// Persistent OS-kernel exclusive file lock serializing read-modify-publish updates to one `.ryocache` file.
///
/// The underlying lockfile is never unlinked while live or stale writers may hold it, eliminating
/// age-based lock theft and stale-owner unlink races. The OS kernel automatically releases the lock
/// when the file descriptor closes on drop or process termination.
pub(super) struct CacheLockGuard {
    /// Open lockfile descriptor holding the OS-kernel exclusive lock until dropped.
    lock_file: File,
}

impl CacheLockGuard {
    /// Acquire the OS-kernel exclusive lock guarding `cache_file` inside `dir`.
    pub(super) fn acquire(dir: &Path, cache_file: &Path) -> Result<Self, CacheError> {
        if fs::create_dir_all(dir).is_err() {
            return Err(CacheError::WriteIo);
        }
        let file_name = cache_file
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("cache");
        let mut lock_name = String::with_capacity(file_name.len().saturating_add(6_usize));
        lock_name.push('.');
        lock_name.push_str(file_name);
        lock_name.push_str(".lock");
        let lock_path = dir.join(lock_name);
        let Ok(lock_file) = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&lock_path)
        else {
            return Err(CacheError::WriteIo);
        };
        if lock_file.lock().is_err() {
            return Err(CacheError::WriteIo);
        }
        Ok(Self { lock_file })
    }
}

impl Drop for CacheLockGuard {
    fn drop(&mut self) {
        if self.lock_file.unlock().is_err() {
            // Closing the descriptor on drop also releases the OS kernel lock.
        }
    }
}
