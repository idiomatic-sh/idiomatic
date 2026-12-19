//! Dispatch findings operations to the store bound at construction.

use super::errors::CacheError;
use super::interface::CacheEntryServicePort;
use super::types::{
    CacheCount, CachePersistence, CachePoint, CacheStoreSpec, Kept, KeptEntry, PackCachePolicy,
    SkippedDirectories,
};
use instrumentation::{CountName, Instruments, MeasurementCount, OutcomeName, PointName};
use ryo_language::author::types::RootPath;
use ryo_query::inbound::use_cases::query::types::{
    CacheSelection, PackCacheSelection, QueryWorkers,
};
use std::sync::{Mutex, PoisonError};

/// Store selected at construction.
pub(super) struct CacheEntryService<I> {
    /// Pure-data store configuration selecting discard, memory, or file behavior.
    spec: CacheStoreSpec,
    /// Retained scopes in oldest-first order for in-process reads and writes.
    scopes: Mutex<Vec<KeptEntry>>,
    /// Measuring kit injected at construction for read and keep events.
    instruments: I,
}

impl<I: Instruments> CacheEntryService<I> {
    /// Open the selected store exactly once. `memory_meter` covers memory-store construction
    /// (`sdk.cache.memory`); non-memory selectors pass `Off`.
    pub(super) fn new<M>(spec: CacheStoreSpec, memory_meter: M, instruments: I) -> Self
    where
        M: Instruments,
    {
        let service = memory_meter.measure(CachePoint::Memory.into(), || Self {
            spec,
            scopes: Mutex::new(Vec::new()),
            instruments,
        });
        drop(memory_meter);
        service
    }
}

impl<I: Instruments> CacheEntryServicePort for CacheEntryService<I> {
    fn persistence(&self) -> CachePersistence {
        self.spec.persistence()
    }

    fn cache(&self) -> Result<Kept, CacheError> {
        self.spec.check_identity()?;
        let point = PointName::from(CachePoint::Read);
        let start = self.instruments.enter(point);
        let guard = self.scopes.lock().unwrap_or_else(PoisonError::into_inner);
        let result = self.spec.read_scopes(&guard);
        drop(guard);
        self.instruments
            .outcome(point, OutcomeName::from(result.outcome));
        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: CountName::from(CacheCount::Scopes),
                value: result.scopes,
            }],
        );
        Ok(result.snapshot)
    }

    fn keep(&self, updates: &Kept) -> Result<(), CacheError> {
        self.spec.check_identity()?;
        let point = PointName::from(CachePoint::Keep);
        let start = self.instruments.enter(point);
        let mut guard = self.scopes.lock().unwrap_or_else(PoisonError::into_inner);
        let result = self.spec.keep_scopes(&mut guard, updates);
        drop(guard);
        self.instruments
            .outcome(point, OutcomeName::from(result.outcome));
        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: CountName::from(CacheCount::Scopes),
                value: result.scopes,
            }],
        );
        Ok(())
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
}
