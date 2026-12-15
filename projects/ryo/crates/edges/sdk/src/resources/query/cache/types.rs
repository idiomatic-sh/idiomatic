//! Public findings store wrapper types for `query cache`.

use super::connections::QueryCacheConnections;
use crate::domain::cache::types::{InProcessStore, KeptRun};
use core::marker::PhantomData;
use instrumentation::Instruments;
use ryo_language::RootPath;
use ryo_query::outbound::cache::types::{CacheBuild, CachePersistence, Kept};
use ryo_query::outbound::load::types::PackCachePolicy;
use ryo_query::{CacheError, CacheOutboundPort, SkippedDirectories, WorkerCount};
use std::path::PathBuf;

/// On-disk findings store retaining its native directory path so walks beneath the same root skip
/// the store directory and closed spreads serialize to one worker.
#[derive(Debug)]
pub(super) struct DiskStore<C> {
    /// Edge filesystem path resolver opened by `connections::connect`.
    pub(super) connections: QueryCacheConnections,
    /// Native directory hosting the on-disk findings store.
    pub(super) directory: PathBuf,
    /// Build identity policy shared with the on-disk pack cache.
    pub(super) build: CacheBuild,
    /// Underlying file cache adapter.
    pub(super) inner: C,
}

/// Discard findings store keeping nothing between rounds.
#[derive(Debug)]
pub struct OffCache<I: Instruments, C> {
    /// Underlying in-process discard store.
    pub(super) inner: InProcessStore<C>,
    /// Marker tying this store to its instrumentation kit type.
    pub(super) kit: PhantomData<I>,
}

impl<I: Instruments, C: CacheOutboundPort> CacheOutboundPort for OffCache<I, C> {
    fn persistence(&self) -> CachePersistence {
        CachePersistence::Discard
    }

    fn read(&self) -> Result<Kept, CacheError> {
        self.inner.read()
    }

    fn keep(&self, updates: &Kept) -> Result<(), CacheError> {
        self.inner.keep(updates)
    }
}

impl<I: Instruments, C: CacheOutboundPort> KeptRun for OffCache<I, C> {
    fn skipped(&self, root: &RootPath) -> SkippedDirectories {
        self.inner.skipped(root)
    }

    fn closed_workers(&self, workers: WorkerCount) -> WorkerCount {
        self.inner.closed_workers(workers)
    }

    fn pack_cache(&self) -> PackCachePolicy {
        self.inner.pack_cache()
    }
}

/// In-process findings store reusing findings across repeated rounds on one `Linter`.
#[derive(Debug)]
pub struct MemoryCache<I: Instruments, C> {
    /// Underlying in-process memory store.
    pub(super) inner: InProcessStore<C>,
    /// Marker tying this store to its instrumentation kit type.
    pub(super) kit: PhantomData<I>,
}

impl<I: Instruments, C: CacheOutboundPort> CacheOutboundPort for MemoryCache<I, C> {
    fn persistence(&self) -> CachePersistence {
        self.inner.persistence()
    }

    fn read(&self) -> Result<Kept, CacheError> {
        self.inner.read()
    }

    fn keep(&self, updates: &Kept) -> Result<(), CacheError> {
        self.inner.keep(updates)
    }
}

impl<I: Instruments, C: CacheOutboundPort> KeptRun for MemoryCache<I, C> {
    fn skipped(&self, root: &RootPath) -> SkippedDirectories {
        self.inner.skipped(root)
    }

    fn closed_workers(&self, workers: WorkerCount) -> WorkerCount {
        self.inner.closed_workers(workers)
    }

    fn pack_cache(&self) -> PackCachePolicy {
        self.inner.pack_cache()
    }
}

/// Persistent on-disk findings store scoped to the running binary's build identity.
#[derive(Debug)]
pub struct FileCache<I: Instruments, C> {
    /// Underlying on-disk findings store.
    pub(super) inner: DiskStore<C>,
    /// Marker tying this store to its instrumentation kit type.
    pub(super) kit: PhantomData<I>,
}

impl<I: Instruments, C: CacheOutboundPort> CacheOutboundPort for FileCache<I, C> {
    fn persistence(&self) -> CachePersistence {
        self.inner.persistence()
    }

    fn read(&self) -> Result<Kept, CacheError> {
        self.inner.read()
    }

    fn keep(&self, updates: &Kept) -> Result<(), CacheError> {
        self.inner.keep(updates)
    }
}

impl<I: Instruments, C: CacheOutboundPort> KeptRun for FileCache<I, C> {
    fn skipped(&self, root: &RootPath) -> SkippedDirectories {
        self.inner.skipped(root)
    }

    fn closed_workers(&self, workers: WorkerCount) -> WorkerCount {
        self.inner.closed_workers(workers)
    }

    fn pack_cache(&self) -> PackCachePolicy {
        self.inner.pack_cache()
    }
}

/// Instrumented SDK cache selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CachePoint {
    /// Construct the retained in-process store.
    Memory,
}

impl From<CachePoint> for instrumentation::PointName {
    fn from(point: CachePoint) -> Self {
        match point {
            CachePoint::Memory => {
                const { instrumentation::point_literal(super::constants::MEMORY) }
            }
        }
    }
}
