//! Dispatch findings operations to the workflow cache store bound at construction.

use super::errors::CacheError;
use super::interface::CacheEntryServicePort;
use super::types::{
    CacheBacking, CachePersistence, CachePoint, CacheStoreSpec, Kept, PackCachePolicy,
    SkippedDirectories,
};
use instrumentation::Instruments;
use ryo_language::author::types::RootPath;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::QueryKeptScopes;
use ryo_query::inbound::use_cases::query::types::{
    CacheSelection, PackCacheSelection, QueryWorkers,
};

/// Store selected at construction backed by a real [`QueryUseCase`] cache adapter.
pub(super) struct CacheEntryService<Q> {
    /// Pure-data store configuration selecting walk skips, worker caps, and pack policy.
    spec: CacheStoreSpec,
    /// Real workflow cache backend (`CacheFileAdapter`, `CacheMemoryAdapter`, or `CacheDiscardAdapter`).
    workflow: Q,
}

impl<Q: QueryUseCase> CacheEntryService<Q> {
    /// Open the selected store exactly once. `memory_meter` covers memory-store construction
    /// (`sdk.cache.memory`); non-memory selectors pass `Off`.
    pub(super) fn new<M>(spec: CacheStoreSpec, workflow: Q, memory_meter: M) -> Self
    where
        M: Instruments,
    {
        let service = memory_meter.measure(CachePoint::Memory.into(), || Self { spec, workflow });
        drop(memory_meter);
        service
    }
}

impl<Q: QueryUseCase> CacheEntryServicePort for CacheEntryService<Q> {
    fn persistence(&self) -> CachePersistence {
        self.spec.persistence()
    }

    fn cache(&self) -> Result<Kept, CacheError> {
        self.check_build_identity()?;
        let status = self.spec.build_status();
        self.workflow
            .cache_read()
            .map(Kept::from)
            .map_err(|err| CacheError::from(err).for_build_status(status))
    }

    fn keep(&self, updates: &Kept) -> Result<(), CacheError> {
        self.check_build_identity()?;
        let scopes = updates.to_query_scopes();
        let status = self.spec.build_status();
        self.workflow
            .cache_keep(QueryKeptScopes(scopes))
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
        self.workflow
            .cache_build_identity()
            .map(|_id| ())
            .map_err(|err| CacheError::from(err).into_unidentified())
    }

    fn backing(&self) -> CacheBacking {
        self.spec.backing()
    }
}
