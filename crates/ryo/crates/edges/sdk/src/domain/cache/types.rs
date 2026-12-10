//! The `KeptRun` port that connects a caller-chosen findings store to SDK composition.

use ryo_language::RootPath;
use ryo_query::outbound::cache::types::Kept;
use ryo_query::{CacheError, CachePort, SkippedDirectories, WorkerCount};
use std::sync::Arc;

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
/// consult the same store instance without requiring `C: Clone`.
#[derive(Debug)]
pub(crate) struct SharedKeptRun<C>(Arc<C>);

impl<C> SharedKeptRun<C> {
    /// Wraps `cache` in a shared handle for composition.
    #[must_use = "pass the shared cache handle into SDK composition"]
    pub(crate) fn new(cache: C) -> Self {
        Self(Arc::new(cache))
    }
}

impl<C> Clone for SharedKeptRun<C> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<C: CachePort> CachePort for SharedKeptRun<C> {
    fn read(&self) -> Result<Kept, CacheError> {
        self.0.read()
    }

    fn keep(&self, updates: &Kept) -> Result<(), CacheError> {
        self.0.keep(updates)
    }
}

impl<C: KeptRun> KeptRun for SharedKeptRun<C> {
    fn skipped(&self, root: &RootPath) -> SkippedDirectories {
        self.0.skipped(root)
    }

    fn closed_workers(&self, workers: WorkerCount) -> WorkerCount {
        self.0.closed_workers(workers)
    }
}
