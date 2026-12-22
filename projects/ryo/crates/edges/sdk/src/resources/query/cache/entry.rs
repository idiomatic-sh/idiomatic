//! Dispatch findings operations to the workflow cache store bound at construction.

use super::errors::CacheError;
use super::interface::CacheEntryServicePort;
use super::types::{
    CacheBacking, CachePersistence, CachePoint, CacheStoreSpec, Kept, PackCachePolicy,
    SkippedDirectories,
};

use instrumentation::Instruments;
use ryo_language::author::types::RootPath;
use ryo_query::inbound::use_cases::query::errors::QueryError;

use ryo_query::inbound::use_cases::query::types::{
    CacheSelection, PackCacheSelection, QueryWorkers,
};
use ryo_query::inbound::use_cases::query::types::{
    QueryBuildIdentity, QueryCacheKeepOutcome, QueryCacheSnapshot, QueryKeptScopes, QueryLookup,
    QueryStore,
};

/// Store selected at construction backed by a real [`QueryStore`] cache adapter.
pub(super) struct CacheEntryService<R, W> {
    /// Pure-data store configuration selecting walk skips, worker caps, and pack policy.
    spec: CacheStoreSpec,
    /// Real workflow cache backend (`CacheFileAdapter`, `CacheMemoryAdapter`, or `CacheDiscardAdapter`).
    workflow: QueryStore<R, W>,
}

impl<R, W> CacheEntryService<R, W> {
    /// Bind the selected store once.
    pub(super) fn new(
        spec: CacheStoreSpec,
        workflow: QueryStore<R, W>,
        memory_meter: impl Instruments,
    ) -> Self {
        let service = memory_meter.measure(CachePoint::Memory.into(), || Self { spec, workflow });
        drop(memory_meter);
        service
    }
}

impl<R, B, W> CacheEntryServicePort for CacheEntryService<QueryLookup<R, B>, W>
where
    R: Fn() -> Result<QueryCacheSnapshot, QueryError> + Send + Sync,
    B: Fn() -> Result<QueryBuildIdentity, QueryError> + Send + Sync,
    W: Fn(QueryKeptScopes) -> Result<QueryCacheKeepOutcome, QueryError> + Send + Sync,
{
    fn persistence(&self) -> CachePersistence {
        self.spec.persistence()
    }

    fn cache(&self) -> Result<Kept, CacheError> {
        self.check_build_identity()?;
        let status = self.spec.build_status();
        (self.workflow.lookup.read)()
            .map(Kept::from)
            .map_err(|err| CacheError::from(err).for_build_status(status))
    }

    fn keep(&self, updates: &Kept) -> Result<(), CacheError> {
        self.check_build_identity()?;
        let scopes = updates.to_query_scopes();
        let status = self.spec.build_status();
        (self.workflow.keep)(QueryKeptScopes(scopes))
            .map(|_outcome| ())
            .map_err(|err| CacheError::from(err).for_build_status(status))
    }

    fn skipped(&self, root: &RootPath) -> SkippedDirectories {
        self.spec.skipped(root)
    }

    fn closed_workers(&self, workers: QueryWorkers) -> QueryWorkers {
        self.spec.closed_workers(workers)
    }

    fn pack_cache(&self) -> PackCachePolicy {
        self.spec.pack_cache()
    }

    fn cache_selection(&self) -> CacheSelection {
        self.spec.cache_selection()
    }

    fn pack_cache_selection(&self) -> PackCacheSelection {
        self.spec.pack_cache_selection()
    }

    fn check_build_identity(&self) -> Result<(), CacheError> {
        (self.workflow.lookup.identity)()
            .map(|_id| ())
            .map_err(|err| CacheError::from(err).into_unidentified())
    }

    fn backing(&self) -> CacheBacking {
        self.spec.backing()
    }
}
