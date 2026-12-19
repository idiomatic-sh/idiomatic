//! SDK findings cache types and pure-data storage policy supplied to query execution.

use super::connections::QueryCacheConnections;
use super::constants::{
    COUNT_SCOPES, MAX_KEPT_SCOPES, MEMORY, OUTCOME_EMPTY, OUTCOME_LOADED, OUTCOME_UNCHANGED,
    OUTCOME_WRITTEN, POINT_KEEP, POINT_READ,
};
use super::errors::CacheError;
use core::fmt::{Display, Formatter, Result as FmtResult};
use instrumentation::{CountAmount, CountName, OutcomeName, PointName};
use ryo_language::author::types::{FilePath, RootPath};
use ryo_query::inbound::use_cases::query::types::{
    CacheSelection, PackCacheSelection, QueryBuildTag, QueryDiagnostic, QueryWorkers,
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

/// Structured outcome of reading scopes from a `CacheEntryService`.
pub(super) struct CacheReadOutcome {
    /// Snapshot returned to the caller.
    pub(super) snapshot: Kept,
    /// Recorded cache read outcome.
    pub(super) outcome: CacheOutcome,
    /// Number of retained scopes observed.
    pub(super) scopes: CountAmount,
}

/// Structured outcome of applying scope updates inside a `CacheEntryService`.
pub(super) struct CacheKeepOutcome {
    /// Recorded cache keep outcome.
    pub(super) outcome: CacheOutcome,
    /// Number of retained scopes after applying updates.
    pub(super) scopes: CountAmount,
}

impl CacheStoreSpec {
    /// Whether this specification promises retention across calls.
    pub(super) const fn persistence(&self) -> CachePersistence {
        match self {
            Self::Discard => CachePersistence::Discard,
            Self::Memory | Self::File { .. } => CachePersistence::Active,
        }
    }

    /// Rejects operations on a disk store whose build identity could not be resolved.
    pub(super) fn check_identity(&self) -> Result<(), CacheError> {
        let Self::File { location, .. } = self else {
            return Ok(());
        };
        match &location.build {
            CacheBuild::Running | CacheBuild::Explicit(_) => Ok(()),
            CacheBuild::Unavailable(reason) => Err(CacheError::Unidentified {
                reason: QueryDiagnostic::from(reason.0.clone()),
            }),
        }
    }

    /// Snapshots `scopes` according to this store's retention policy.
    pub(super) fn read_scopes(&self, scopes: &[KeptEntry]) -> CacheReadOutcome {
        match self {
            Self::Discard => CacheReadOutcome {
                snapshot: Kept::default(),
                outcome: CacheOutcome::Empty,
                scopes: CountAmount::from(0_u64),
            },
            Self::Memory | Self::File { .. } => {
                let snapshot = scopes.to_vec();
                let outcome = if snapshot.is_empty() {
                    CacheOutcome::Empty
                } else {
                    CacheOutcome::Loaded
                };
                let count = CountAmount::from(u64::try_from(snapshot.len()).unwrap_or(u64::MAX));
                CacheReadOutcome {
                    snapshot: Kept { scopes: snapshot },
                    outcome,
                    scopes: count,
                }
            }
        }
    }

    /// Merges `updates` into `scopes` according to this store's retention policy and cap.
    pub(super) fn keep_scopes(
        &self,
        scopes: &mut Vec<KeptEntry>,
        updates: &Kept,
    ) -> CacheKeepOutcome {
        match self {
            Self::Discard => CacheKeepOutcome {
                outcome: CacheOutcome::Unchanged,
                scopes: CountAmount::from(0_u64),
            },
            Self::Memory | Self::File { .. } => {
                let mut changed = false;
                for entry in &updates.scopes {
                    if let Some(pos) = scopes.iter().position(|existing| existing.key == entry.key)
                    {
                        let is_last = pos + 1_usize == scopes.len();
                        let same_scope = scopes
                            .get(pos)
                            .is_some_and(|existing| existing.scope == entry.scope);
                        if is_last && same_scope {
                            continue;
                        }
                        let _removed = scopes.remove(pos);
                    }
                    scopes.push(entry.clone());
                    changed = true;
                }
                if scopes.len() > MAX_KEPT_SCOPES {
                    let excess = scopes.len() - MAX_KEPT_SCOPES;
                    let _drained = scopes.drain(..excess);
                    changed = true;
                }
                let outcome = if changed {
                    CacheOutcome::Written
                } else {
                    CacheOutcome::Unchanged
                };
                let count = CountAmount::from(u64::try_from(scopes.len()).unwrap_or(u64::MAX));
                CacheKeepOutcome {
                    outcome,
                    scopes: count,
                }
            }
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
    pub(super) fn cache_selection(&self) -> CacheSelection {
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
    /// Read snapshot from a cache store.
    Read,
    /// Write snapshot updates to a cache store.
    Keep,
}

impl From<CachePoint> for PointName {
    fn from(point: CachePoint) -> Self {
        match point {
            CachePoint::Memory => const { instrumentation::point_literal(MEMORY) },
            CachePoint::Read => const { instrumentation::point_literal(POINT_READ) },
            CachePoint::Keep => const { instrumentation::point_literal(POINT_KEEP) },
        }
    }
}

/// Closed outcome vocabulary for SDK cache store measurements.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CacheOutcome {
    /// Read returned no retained scopes.
    Empty,
    /// Read returned retained scopes.
    Loaded,
    /// Keep stored new or updated scopes.
    Written,
    /// Keep made no change.
    Unchanged,
}

impl From<CacheOutcome> for OutcomeName {
    fn from(outcome: CacheOutcome) -> Self {
        match outcome {
            CacheOutcome::Empty => const { instrumentation::outcome_literal(OUTCOME_EMPTY) },
            CacheOutcome::Loaded => const { instrumentation::outcome_literal(OUTCOME_LOADED) },
            CacheOutcome::Written => const { instrumentation::outcome_literal(OUTCOME_WRITTEN) },
            CacheOutcome::Unchanged => {
                const { instrumentation::outcome_literal(OUTCOME_UNCHANGED) }
            }
        }
    }
}

/// Closed count vocabulary for SDK cache store measurements.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CacheCount {
    /// Number of retained scopes.
    Scopes,
}

impl From<CacheCount> for CountName {
    fn from(count: CacheCount) -> Self {
        match count {
            CacheCount::Scopes => const { instrumentation::count_literal(COUNT_SCOPES) },
        }
    }
}
