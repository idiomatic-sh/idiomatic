//! SDK findings cache types and pure-data storage policy supplied to query execution.

use super::connections::QueryCacheConnections;
use super::constants::MEMORY;
use core::fmt::{Display, Formatter, Result as FmtResult};
use instrumentation::PointName;
use ryo_language::author::types::{Bytes, FilePath, RootPath};
use ryo_query::inbound::use_cases::query::types::{
    CacheSelection, PackCacheSelection, QueryBuildTag, QueryCachePersistence, QueryCacheSnapshot,
    QueryDiagnostic, QueryKeptScope, QueryScopeKey, QueryWorkers,
};
use std::path::{Path, PathBuf};

/// Whether a cache store retains findings across runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CachePersistence {
    /// Every write is discarded and reads are always empty.
    Discard,
    /// Written scopes are retained for reuse.
    Active,
}

impl From<QueryCachePersistence> for CachePersistence {
    fn from(persistence: QueryCachePersistence) -> Self {
        match persistence {
            QueryCachePersistence::Active => Self::Active,
            QueryCachePersistence::Discard => Self::Discard,
        }
    }
}

/// Fixed-width scope key identifying one cached entry.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct KeptKey(pub [u8; 16]);

/// Encoded payload bytes for one cached scope.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeptRecord(pub Vec<u8>);

impl From<Vec<u8>> for KeptRecord {
    fn from(value: Vec<u8>) -> Self {
        Self(value)
    }
}

/// Stored findings payload for one scope key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeptScope {
    /// Complete encoded record for this scope.
    pub whole: KeptRecord,
}

/// One keyed findings record in a cache snapshot.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeptEntry {
    /// Scope key.
    pub key: KeptKey,
    /// Retained scope payload.
    pub scope: KeptScope,
}

/// Ordered snapshot of cached findings scopes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Kept {
    /// Retained scopes in oldest-first order.
    pub scopes: Vec<KeptEntry>,
}

impl From<QueryCacheSnapshot> for Kept {
    fn from(snapshot: QueryCacheSnapshot) -> Self {
        Self {
            scopes: snapshot
                .scopes
                .into_iter()
                .map(|entry| KeptEntry {
                    key: KeptKey(entry.key.0),
                    scope: KeptScope {
                        whole: KeptRecord(Vec::from(entry.payload.as_ref())),
                    },
                })
                .collect(),
        }
    }
}

impl Kept {
    /// Converts SDK scopes into workflow [`QueryKeptScope`] entries for persistence.
    pub(super) fn to_query_scopes(&self) -> Vec<QueryKeptScope> {
        self.scopes
            .iter()
            .map(|entry| QueryKeptScope {
                key: QueryScopeKey(entry.key.0),
                payload: Bytes::from(entry.scope.whole.0.clone()),
            })
            .collect()
    }
}

/// Explicit binary build identity string scoping a persistent findings cache.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct BuildIdentity(pub String);

impl From<String> for BuildIdentity {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for BuildIdentity {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl AsRef<str> for BuildIdentity {
    fn as_ref(&self) -> &str {
        self.0.as_str()
    }
}

/// Diagnostic failure text when a binary build identity could not be read.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct CacheFailure(pub String);

impl From<String> for CacheFailure {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for CacheFailure {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl AsRef<str> for CacheFailure {
    fn as_ref(&self) -> &str {
        self.0.as_str()
    }
}

impl Display for CacheFailure {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.0.as_str())
    }
}

/// Binary build identity policy for a persistent findings store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CacheBuild {
    /// Identify by the running binary.
    Running,
    /// Identify by an explicit build tag.
    Explicit(BuildIdentity),
    /// Build identification failed with the stored diagnostic.
    Unavailable(CacheFailure),
}

/// Native directory hosting a persistent findings store.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct CacheDirectory(pub(crate) PathBuf);

impl From<PathBuf> for CacheDirectory {
    fn from(value: PathBuf) -> Self {
        Self(value)
    }
}

impl AsRef<Path> for CacheDirectory {
    fn as_ref(&self) -> &Path {
        self.0.as_path()
    }
}

/// Checked directory and build identity for a persistent findings store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CacheLocation {
    /// Directory hosting `findings.bin` and rule packs.
    pub(crate) directory: CacheDirectory,
    /// Binary build identity scoping cached records.
    pub(crate) build: CacheBuild,
}

/// Directory names skipped during repository corpus walks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SkippedDirectories(pub Vec<FilePath>);

/// Explicit build tag scoping on-disk `.ryopack` rule packs.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct PackBuildIdentity(pub String);

impl From<&str> for PackBuildIdentity {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

/// Build identity selector for on-disk `.ryopack` caches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PackBuild {
    /// Scope packs to the running binary.
    Running,
    /// Scope packs to an explicit build identity.
    Explicit(PackBuildIdentity),
}

/// Directory hosting on-disk `.ryopack` rule packs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PackCacheDirectory(pub PathBuf);

impl From<PathBuf> for PackCacheDirectory {
    fn from(value: PathBuf) -> Self {
        Self(value)
    }
}

/// Checked directory and build identity for on-disk `.ryopack` caching.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackCacheLocation {
    /// Cache root directory.
    pub directory: PackCacheDirectory,
    /// Build identity scoping cached packs.
    pub build: PackBuild,
}

/// Whether compiled rule packs are persisted to disk.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum PackCachePolicy {
    /// Never read or write `.ryopack` files.
    #[default]
    Disabled,
    /// Read and write `.ryopack` files under the configured location.
    Enabled(PackCacheLocation),
}

/// A findings store and its matching walk, worker and pack cache policies.
///
/// Select [`CacheAdapter::off`], [`CacheAdapter::memory`] or [`CacheAdapter::at`] before
/// constructing the linter.
#[derive(Debug)]
pub struct CacheAdapter<C> {
    /// Bound entry for findings operations.
    pub(crate) entry: C,
}

/// Unchecked native directory and build identity selected at the SDK edge.
pub(crate) struct CacheSettingsSchema {
    /// Native store directory.
    pub(crate) directory: PathBuf,
    /// Identity of the binary that owns these findings.
    pub(crate) build: CacheBuild,
}

/// Pure-data store configuration selecting discard, in-process memory, or disk cache behavior.
#[derive(Clone, Debug)]
pub(crate) enum CacheStoreSpec {
    /// Every write is discarded and every read returns empty.
    Discard,
    /// Bounded in-process findings store preserving oldest-first recency ordering.
    Memory,
    /// Disk-backed findings and `.ryopack` store rooted at `location`.
    File {
        /// Filesystem path resolver opened at the SDK edge.
        connections: QueryCacheConnections,
        /// Checked cache directory and build identity.
        location: CacheLocation,
    },
}

/// Whether a cache store is backed by an on-disk directory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CacheBacking {
    /// Discard or in-memory store with no on-disk directory to skip.
    Volatile,
    /// Persistent on-disk store that may reside beneath a scanned root.
    FileBacked,
}

/// Whether a store's build identity configuration is statically known to be unavailable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CacheBuildStatus {
    /// Build identity is available (or resolved from the running binary).
    Available,
    /// Caller injected an unavailable build identity.
    Unavailable,
}

impl CacheStoreSpec {
    /// Whether this specification promises retention across calls.
    pub(super) const fn persistence(&self) -> CachePersistence {
        match self {
            Self::Discard => CachePersistence::Discard,
            Self::Memory | Self::File { .. } => CachePersistence::Active,
        }
    }

    /// Returns whether this store's build identity is statically unavailable.
    pub(super) const fn build_status(&self) -> CacheBuildStatus {
        match self {
            Self::File {
                location:
                    CacheLocation {
                        build: CacheBuild::Unavailable(_),
                        ..
                    },
                ..
            } => CacheBuildStatus::Unavailable,
            Self::Discard | Self::Memory | Self::File { .. } => CacheBuildStatus::Available,
        }
    }

    /// Returns whether this store is backed by an on-disk directory.
    pub(super) const fn backing(&self) -> CacheBacking {
        match self {
            Self::Discard | Self::Memory => CacheBacking::Volatile,
            Self::File { .. } => CacheBacking::FileBacked,
        }
    }

    /// Returns the directories a disk walk beneath `root` must skip for this store.
    pub(super) fn skipped(&self, root: &RootPath) -> SkippedDirectories {
        let Self::File {
            connections,
            location,
        } = self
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

    /// Returns the worker count permitted for closed cross-file project spreads.
    pub(super) const fn closed_workers(&self, workers: QueryWorkers) -> QueryWorkers {
        match self {
            Self::Discard | Self::Memory => workers,
            Self::File { .. } => QueryWorkers(1_u32),
        }
    }

    /// Returns the on-disk rule pack cache policy backed by this store.
    pub(super) fn pack_cache(&self) -> PackCachePolicy {
        let Self::File { location, .. } = self else {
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

    /// Translates this store's findings policy into a workflow [`CacheSelection`].
    pub(crate) fn cache_selection(&self) -> CacheSelection {
        match self {
            Self::Discard => CacheSelection::Discard,
            Self::Memory => CacheSelection::Memory,
            Self::File { location, .. } => match &location.build {
                CacheBuild::Running => CacheSelection::FileRunning {
                    directory: location.directory.0.clone(),
                },
                CacheBuild::Explicit(identity) => CacheSelection::FileExplicit {
                    directory: location.directory.0.clone(),
                    build: QueryBuildTag::from(identity.0.clone()),
                },
                CacheBuild::Unavailable(failure) => CacheSelection::FileUnavailable {
                    directory: location.directory.0.clone(),
                    failure: QueryDiagnostic::from(failure.0.clone()),
                },
            },
        }
    }

    /// Translates this store's rule-pack policy into a workflow [`PackCacheSelection`].
    pub(super) fn pack_cache_selection(&self) -> PackCacheSelection {
        match self {
            Self::Discard | Self::Memory => PackCacheSelection::Disabled,
            Self::File { location, .. } => match &location.build {
                CacheBuild::Running => PackCacheSelection::Running {
                    directory: location.directory.0.clone(),
                },
                CacheBuild::Explicit(identity) => PackCacheSelection::Explicit {
                    directory: location.directory.0.clone(),
                    build: QueryBuildTag::from(identity.0.clone()),
                },
                CacheBuild::Unavailable(_) => PackCacheSelection::Unavailable {
                    directory: location.directory.0.clone(),
                },
            },
        }
    }
}

/// Instrumented SDK cache points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CachePoint {
    /// Construct the retained in-process store.
    Memory,
}

impl From<CachePoint> for PointName {
    fn from(point: CachePoint) -> Self {
        match point {
            CachePoint::Memory => const { instrumentation::point_literal(MEMORY) },
        }
    }
}
