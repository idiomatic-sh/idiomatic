//! SDK findings cache and the policy it supplies to query execution.
use super::connections::QueryCacheConnections;
use super::interface::CacheEntryServicePort;
use crate::domain::cache::types::KeptRun;
use instrumentation::PointName;
use ryo_language::RootPath;
use ryo_query::outbound::cache::types::{CacheBuild, CacheLocation, CachePersistence, Kept};
use ryo_query::outbound::load::types::{
    PackBuild, PackBuildIdentity, PackCacheDirectory, PackCacheLocation, PackCachePolicy,
};
use ryo_query::{CacheError, CacheOutboundPort, SkippedDirectories, WorkerCount};
use std::path::{Path, PathBuf};

/// A findings store and its matching walk, worker and pack cache policies.
///
/// Select [`CacheAdapter::off`], [`CacheAdapter::memory`] or [`CacheAdapter::at`] before constructing the linter.
#[derive(Debug)]
pub struct CacheAdapter<C> {
    /// Bound entry for findings operations.
    pub(crate) entry: C,
    /// Storage policy matching the bound entry.
    pub(crate) inputs: CacheInputs,
}

/// Unchecked native directory and build identity selected at the SDK edge.
pub(crate) struct CacheSettingsSchema {
    /// Native store directory.
    pub(crate) directory: PathBuf,
    /// Identity of the binary that owns these findings.
    pub(crate) build: CacheBuild,
}

impl<C: CacheEntryServicePort> CacheOutboundPort for CacheAdapter<C> {
    fn persistence(&self) -> CachePersistence {
        self.entry.persistence()
    }

    fn read(&self) -> Result<Kept, CacheError> {
        self.entry.cache()
    }

    fn keep(&self, updates: &Kept) -> Result<(), CacheError> {
        self.entry.keep(updates)
    }
}

impl<C: CacheEntryServicePort> KeptRun for CacheAdapter<C> {
    fn skipped(&self, root: &RootPath) -> SkippedDirectories {
        let CacheInputs::Disk {
            connections,
            location,
        } = &self.inputs
        else {
            return SkippedDirectories(Vec::new());
        };
        SkippedDirectories(
            connections
                .store_skip(location.directory.as_ref(), Path::new(root.as_ref()))
                .into_iter()
                .collect(),
        )
    }

    fn closed_workers(&self, workers: WorkerCount) -> WorkerCount {
        match self.inputs {
            CacheInputs::InProcess => workers,
            CacheInputs::Disk { .. } => WorkerCount::from(1_u32),
        }
    }

    fn pack_cache(&self) -> PackCachePolicy {
        let CacheInputs::Disk { location, .. } = &self.inputs else {
            return PackCachePolicy::Disabled;
        };
        let build = match &location.build {
            CacheBuild::Running => PackBuild::Running,
            CacheBuild::Explicit(identity) => {
                PackBuild::Explicit(PackBuildIdentity::from(identity.0.as_ref()))
            }
            CacheBuild::Unavailable(_) => return PackCachePolicy::Disabled,
        };
        PackCachePolicy::Enabled(PackCacheLocation {
            directory: PackCacheDirectory::from(location.directory.0.clone()),
            build,
        })
    }
}

/// Filesystem policy paired with the selected store.
#[derive(Debug)]
pub(crate) enum CacheInputs {
    /// Memory and discard stores need no disk coordination.
    InProcess,
    /// The pack and findings caches share a single checked location.
    Disk {
        /// Resolver opened at the SDK edge.
        connections: QueryCacheConnections,
        /// Directory and build identity used by the file adapter.
        location: CacheLocation,
    },
}

/// Instrumented SDK cache selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CachePoint {
    /// Construct the retained in-process store.
    Memory,
}

impl From<CachePoint> for PointName {
    fn from(point: CachePoint) -> Self {
        match point {
            CachePoint::Memory => {
                const { instrumentation::point_literal(super::constants::MEMORY) }
            }
        }
    }
}
