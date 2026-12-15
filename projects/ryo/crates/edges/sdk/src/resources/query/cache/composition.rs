//! Cache adapter wiring, canonical store-directory walk-skip computation, and schema checks.

use super::connections::QueryCacheConnections;
use super::schemas::read as read_cache_directory;
use super::types::{DiskStore, FileCache, MemoryCache, OffCache};
use crate::domain::cache::types::{InProcessStore, KeptRun};
use core::marker::PhantomData;
use instrumentation::{Instruments, Off as InstrumentsOff};
use ryo_language::{FilePath, RootPath};
use ryo_query::outbound::cache::types::{
    CacheBuild, CacheDirectory, CacheLocation, CachePersistence, Kept,
};
use ryo_query::outbound::load::types::{
    PackBuild, PackBuildIdentity, PackCacheDirectory, PackCacheLocation, PackCachePolicy,
};
use ryo_query::{CacheError, CacheOutboundPort, SkippedDirectories, WorkerCount};
use std::path::{Path, PathBuf};

/// Canonical leading dot written into root-relative walk-skip entries.
const SKIP_DOT: char = '.';

/// Canonical path separator written into root-relative walk-skip entries.
const SKIP_SEPARATOR: char = '/';

impl<C: CacheOutboundPort> CacheOutboundPort for DiskStore<C> {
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

impl<C: CacheOutboundPort> KeptRun for DiskStore<C> {
    fn skipped(&self, root: &RootPath) -> SkippedDirectories {
        if self.directory.as_os_str().is_empty() {
            return SkippedDirectories(Vec::new());
        }
        match store_skip_with(&self.connections, &self.directory, Path::new(root.as_ref())) {
            Some(entry) => SkippedDirectories(vec![entry]),
            None => SkippedDirectories(Vec::new()),
        }
    }

    fn closed_workers(&self, _workers: WorkerCount) -> WorkerCount {
        WorkerCount::from(1_u32)
    }

    fn pack_cache(&self) -> PackCachePolicy {
        if self.directory.as_os_str().is_empty() {
            return PackCachePolicy::Disabled;
        }
        let build = match &self.build {
            CacheBuild::Running => PackBuild::Running,
            CacheBuild::Explicit(identity) => {
                PackBuild::Explicit(PackBuildIdentity::from(identity.0.as_ref()))
            }
            CacheBuild::Unavailable(_) => return PackCachePolicy::Disabled,
        };
        PackCachePolicy::Enabled(PackCacheLocation {
            directory: PackCacheDirectory::from(self.directory.clone()),
            build,
        })
    }
}

/// Supplied cache dependencies wired by [`compose`].
pub(crate) struct QueryCacheParts<C> {
    /// Underlying cache port selected by the builder.
    pub(crate) store: C,
}

/// Wires an in-process [`KeptRun`] store from its supplied cache adapter; it only constructs.
pub(crate) fn compose<C>(parts: QueryCacheParts<C>) -> InProcessStore<C> {
    InProcessStore::new(parts.store)
}

/// Computes the `./`-prefixed root-relative skip path when `store` lies strictly beneath `root`,
/// or `None` when `store` is equal to, above, or outside `root` or contains non-UTF-8 components.
#[cfg(test)]
pub(super) fn store_skip(
    connections: &QueryCacheConnections,
    store: &Path,
    root: &Path,
) -> Option<FilePath> {
    store_skip_with(connections, store, root)
}

/// Computes the `./`-prefixed root-relative skip path using `connections` for path resolution.
fn store_skip_with(
    connections: &QueryCacheConnections,
    store: &Path,
    root: &Path,
) -> Option<FilePath> {
    let (Some(store), Some(root)) = (
        connections.canonical_or_lexical(store),
        connections.canonical_or_lexical(root),
    ) else {
        return None;
    };
    let Ok(beneath) = store.strip_prefix(root) else {
        return None;
    };
    if beneath.as_os_str().is_empty() {
        return None;
    }
    let mut skip = String::new();
    skip.push(SKIP_DOT);
    for part in beneath.components() {
        let segment = part.as_os_str().to_str()?;
        skip.push(SKIP_SEPARATOR);
        skip.push_str(segment);
    }
    Some(FilePath::from(skip))
}

/// Builds the discard findings store that keeps nothing across calls.
#[must_use = "pass the constructed cache store into Linter::new or Linter::instrumented"]
pub(crate) fn build_off() -> OffCache<InstrumentsOff, impl CacheOutboundPort> {
    build_off_with(InstrumentsOff)
}

/// Builds the discard adapter on the caller's kit without enabling persistence.
#[must_use = "pass the constructed cache store into Linter::new or Linter::instrumented"]
pub(crate) fn build_off_with<I>(kit: I) -> OffCache<I, impl CacheOutboundPort>
where
    I: Instruments,
{
    OffCache {
        inner: compose(QueryCacheParts {
            store: ryo_query::outbound::cache::factory::discard(kit),
        }),
        kit: PhantomData,
    }
}

/// Builds an uninstrumented in-process memory findings store.
#[must_use = "pass the constructed cache store into Linter::new or Linter::instrumented"]
pub(crate) fn build_memory_silent() -> MemoryCache<InstrumentsOff, impl CacheOutboundPort> {
    build_memory(InstrumentsOff)
}

/// Builds an in-process memory findings store instrumented with `kit`.
#[must_use = "pass the constructed cache store into Linter::new or Linter::instrumented"]
pub(crate) fn build_memory<I>(kit: I) -> MemoryCache<I, impl CacheOutboundPort>
where
    I: Instruments,
{
    MemoryCache {
        inner: compose(QueryCacheParts {
            store: ryo_query::outbound::cache::factory::memory(kit),
        }),
        kit: PhantomData,
    }
}

/// Builds an uninstrumented persistent file findings store at `directory`.
#[must_use = "pass the constructed cache store into Linter::new or Linter::instrumented"]
pub(crate) fn build_at_silent(
    connections: QueryCacheConnections,
    directory: PathBuf,
) -> FileCache<InstrumentsOff, impl CacheOutboundPort> {
    build_at(connections, directory, InstrumentsOff)
}

/// Builds a persistent file findings store at `directory` using the running binary's build
/// identity and instrumented with `kit`.
#[must_use = "pass the constructed cache store into Linter::new or Linter::instrumented"]
pub(crate) fn build_at<I>(
    connections: QueryCacheConnections,
    directory: PathBuf,
    kit: I,
) -> FileCache<I, impl CacheOutboundPort>
where
    I: Instruments,
{
    build_at_with_build(connections, directory, CacheBuild::Running, kit)
}

/// Builds a persistent file findings store at `directory` with an explicit [`CacheBuild`] policy,
/// validating `directory` through [`super::schemas::read`].
#[must_use = "pass the constructed cache store into Linter::new or Linter::instrumented"]
pub(crate) fn build_at_with_build<I>(
    connections: QueryCacheConnections,
    directory: PathBuf,
    build: CacheBuild,
    kit: I,
) -> FileCache<I, impl CacheOutboundPort>
where
    I: Instruments,
{
    let (checked_dir, effective_build) = match read_cache_directory(directory) {
        Ok(valid_dir) => (valid_dir, build),
        Err(failure) => (PathBuf::new(), CacheBuild::Unavailable(failure)),
    };
    let location = CacheLocation {
        directory: CacheDirectory::from(checked_dir.clone()),
        build: effective_build.clone(),
    };
    FileCache {
        inner: DiskStore {
            connections,
            directory: checked_dir,
            build: effective_build,
            inner: ryo_query::outbound::cache::factory::file(location, kit),
        },
        kit: PhantomData,
    }
}
