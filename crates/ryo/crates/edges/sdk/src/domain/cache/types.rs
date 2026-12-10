//! The `KeptRun` port that connects a caller-chosen findings store to SDK composition.

use ryo_language::RootPath;
use ryo_query::outbound::cache::types::Kept;
use ryo_query::{CacheError, CachePort, SkippedDirectories, WorkerCount};
use std::sync::{Arc, OnceLock};

/// Findings store supplied by the caller to `Linter::new` and `Linter::instrumented`.
///
/// The three built-in adapters (`cache::off`, `cache::memory`, and `cache::at`) implement this
/// trait; a caller may also implement it for a custom store.
pub trait KeptRun: CachePort {
    /// Returns the directories a disk walk beneath `root` must skip for this store.
    fn skipped(&self, root: &RootPath) -> SkippedDirectories;

    /// Returns the worker count permitted for closed cross-file project spreads.
    fn closed_workers(&self, workers: WorkerCount) -> WorkerCount;
}

/// Shareable handle wrapping a caller-supplied [`KeptRun`] so corpus walks and query execution
/// consult the same store instance without requiring `C: Clone`, while remembering any
/// [`CacheError::Unidentified`] failure observed at store open for REQ-SDK-9 enforcement.
#[derive(Debug)]
pub(crate) struct SharedKeptRun<C> {
    /// Caller-supplied findings store.
    inner: Arc<C>,
    /// Retained display text of an [`CacheError::Unidentified`] refusal observed during `read()`.
    unidentified: Arc<OnceLock<String>>,
}

impl<C> SharedKeptRun<C> {
    /// Wraps `cache` in a shared handle for composition.
    #[must_use = "pass the shared cache handle into SDK composition"]
    pub(crate) fn new(cache: C) -> Self {
        Self {
            inner: Arc::new(cache),
            unidentified: Arc::new(OnceLock::new()),
        }
    }

    /// Returns the formatted [`CacheError::Unidentified`] message if the store failed build
    /// identification during lookup.
    #[must_use = "check whether cache build identification failed"]
    pub(crate) fn unidentified_reason(&self) -> Option<&str> {
        self.unidentified.get().map(String::as_str)
    }
}

impl<C> Clone for SharedKeptRun<C> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
            unidentified: Arc::clone(&self.unidentified),
        }
    }
}

impl<C: CachePort> CachePort for SharedKeptRun<C> {
    fn read(&self) -> Result<Kept, CacheError> {
        let result = self.inner.read();
        if let Err(err) = &result
            && matches!(err, CacheError::Unidentified { .. })
        {
            let _stored = self.unidentified.set(err.to_string());
        }
        result
    }

    fn keep(&self, updates: &Kept) -> Result<(), CacheError> {
        self.inner.keep(updates)
    }
}

impl<C: KeptRun> KeptRun for SharedKeptRun<C> {
    fn skipped(&self, root: &RootPath) -> SkippedDirectories {
        self.inner.skipped(root)
    }

    fn closed_workers(&self, workers: WorkerCount) -> WorkerCount {
        self.inner.closed_workers(workers)
    }
}
