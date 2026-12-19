//! Findings cache contract exposed to the SDK's query cache handle and linter composition.

use super::errors::CacheError;
use super::types::{
    CacheAdapter, CacheBacking, CachePersistence, Kept, PackCachePolicy, SkippedDirectories,
};
use ryo_language::author::types::RootPath;
use ryo_query::inbound::use_cases::query::types::{
    CacheSelection, PackCacheSelection, QueryWorkers,
};

/// Access the selected findings store across successive queries.
pub trait CacheEntryServicePort: Send + Sync {
    /// Whether a subsequent query can reuse the findings.
    fn persistence(&self) -> CachePersistence;

    /// Snapshot the findings available for reuse by the next query.
    ///
    /// # Errors
    ///
    /// Returns the store's failure when its identity or contents cannot be read.
    fn cache(&self) -> Result<Kept, CacheError>;

    /// Commit the findings for subsequent calls.
    ///
    /// # Errors
    ///
    /// Propagates failures from the selected store.
    fn keep(&self, updates: &Kept) -> Result<(), CacheError>;

    /// Returns the directories a disk walk beneath `root` must skip for this store.
    fn skipped(&self, root: &RootPath) -> SkippedDirectories;

    /// Returns the worker count permitted for closed cross-file project spreads.
    fn closed_workers(&self, workers: QueryWorkers) -> QueryWorkers;

    /// Returns the on-disk rule pack cache policy backed by this store.
    fn pack_cache(&self) -> PackCachePolicy;

    /// Translates this store's findings policy into a workflow [`CacheSelection`].
    fn cache_selection(&self) -> CacheSelection;

    /// Translates this store's rule-pack policy into a workflow [`PackCacheSelection`].
    fn pack_cache_selection(&self) -> PackCacheSelection;

    /// Checks whether this store's build identity resolves cleanly (proving `REQ-SDK-9` for file
    /// stores, including `CacheBuild::Running` and `CacheBuild::Unavailable`).
    ///
    /// # Errors
    ///
    /// Returns [`CacheError::Unidentified`] when a file-backed store's build identity cannot be
    /// resolved.
    fn check_build_identity(&self) -> Result<(), CacheError>;

    /// Returns whether this store is backed by an on-disk directory (and thus may require root-relative skips).
    fn backing(&self) -> CacheBacking;
}

impl<C: CacheEntryServicePort> CacheAdapter<C> {
    /// Whether this store retains written findings across calls.
    #[must_use = "inspect cache persistence"]
    pub fn persistence(&self) -> CachePersistence {
        self.entry.persistence()
    }

    /// Snapshot the findings currently held by this store.
    ///
    /// # Errors
    ///
    /// Returns [`CacheError`] when the store cannot be identified or read.
    pub fn read(&self) -> Result<Kept, CacheError> {
        self.entry.cache()
    }

    /// Persist `updates` into this store.
    ///
    /// # Errors
    ///
    /// Returns [`CacheError`] when the store cannot be identified or written.
    pub fn keep(&self, updates: &Kept) -> Result<(), CacheError> {
        self.entry.keep(updates)
    }

    /// Returns the directories a disk walk beneath `root` must skip for this store.
    #[must_use = "pass skipped directories to the repository walker"]
    pub fn skipped(&self, root: &RootPath) -> SkippedDirectories {
        self.entry.skipped(root)
    }

    /// Returns the worker count permitted for closed cross-file project spreads.
    #[must_use = "apply closed-project worker cap"]
    pub fn closed_workers(&self, workers: QueryWorkers) -> QueryWorkers {
        self.entry.closed_workers(workers)
    }

    /// Returns the on-disk rule pack cache policy backed by this store.
    #[must_use = "inspect pack cache policy"]
    pub fn pack_cache(&self) -> PackCachePolicy {
        self.entry.pack_cache()
    }
}
