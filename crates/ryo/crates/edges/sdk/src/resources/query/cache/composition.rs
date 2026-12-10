//! Cache adapter wiring and store-directory walk-skip computation.

use crate::domain::cache::types::KeptRun;
use instrumentation::{Instruments, Off as InstrumentsOff};
use ryo_language::{FilePath, RootPath};
use ryo_query::outbound::cache::types::{CacheBuild, CacheDirectory, CacheLocation, Kept};
use ryo_query::{CacheError, CachePort, SkippedDirectories, WorkerCount};
use std::path::{Component, Path, PathBuf};

/// Canonical leading dot written into root-relative walk-skip entries.
const SKIP_DOT: char = '.';

/// Canonical path separator written into root-relative walk-skip entries.
const SKIP_SEPARATOR: char = '/';

/// Findings store that keeps nothing or keeps in memory, skipping no repository directory and
/// preserving the caller's closed-spread worker count.
#[derive(Debug)]
pub(crate) struct InProcessStore<C> {
    /// Underlying cache port adapter.
    inner: C,
}

impl<C: CachePort> CachePort for InProcessStore<C> {
    fn read(&self) -> Result<Kept, CacheError> {
        self.inner.read()
    }

    fn keep(&self, updates: &Kept) -> Result<(), CacheError> {
        self.inner.keep(updates)
    }
}

impl<C: CachePort> KeptRun for InProcessStore<C> {
    fn skipped(&self, _root: &RootPath) -> SkippedDirectories {
        SkippedDirectories(Vec::new())
    }

    fn closed_workers(&self, workers: WorkerCount) -> WorkerCount {
        workers
    }
}

/// On-disk findings store retaining its native directory path so walks beneath the same root skip
/// the store directory and closed spreads serialize to one worker.
#[derive(Debug)]
pub(crate) struct DiskStore<C> {
    /// Native directory hosting the on-disk findings store.
    directory: PathBuf,
    /// Underlying file cache adapter.
    inner: C,
}

impl<C: CachePort> CachePort for DiskStore<C> {
    fn read(&self) -> Result<Kept, CacheError> {
        self.inner.read()
    }

    fn keep(&self, updates: &Kept) -> Result<(), CacheError> {
        self.inner.keep(updates)
    }
}

impl<C: CachePort> KeptRun for DiskStore<C> {
    fn skipped(&self, root: &RootPath) -> SkippedDirectories {
        match store_skip(&self.directory, Path::new(root.as_ref())) {
            Some(entry) => SkippedDirectories(vec![entry]),
            None => SkippedDirectories(Vec::new()),
        }
    }

    fn closed_workers(&self, _workers: WorkerCount) -> WorkerCount {
        WorkerCount::from(1_u32)
    }
}

/// Supplied cache dependencies wired by [`compose`].
pub(crate) struct QueryCacheParts<C> {
    /// Underlying cache port selected by the builder.
    pub(crate) store: C,
}

/// Wires an in-process [`KeptRun`] store from its supplied cache adapter; it only constructs.
pub(crate) fn compose<C>(parts: QueryCacheParts<C>) -> InProcessStore<C> {
    InProcessStore { inner: parts.store }
}

/// Normalizes `path` against the current working directory without `.` or `..` components so
/// equivalent spellings compare equal without requiring the directory to exist yet.
fn normalized(path: &Path) -> Option<PathBuf> {
    let Ok(absolute) = std::path::absolute(path) else {
        return None;
    };
    let mut parts = PathBuf::new();
    for part in absolute.components() {
        match part {
            Component::ParentDir => {
                let _popped = parts.pop();
            }
            Component::CurDir => {}
            kept @ (Component::Prefix(_) | Component::RootDir | Component::Normal(_)) => {
                parts.push(kept);
            }
        }
    }
    Some(parts)
}

/// Computes the `./`-prefixed root-relative skip path when `store` lies strictly beneath `root`,
/// or `None` when `store` is equal to, above, or outside `root` or contains non-UTF-8 components.
pub(super) fn store_skip(store: &Path, root: &Path) -> Option<FilePath> {
    let (Some(store), Some(root)) = (normalized(store), normalized(root)) else {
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
pub(crate) fn build_off() -> impl KeptRun {
    compose(QueryCacheParts {
        store: ryo_query::outbound::cache::factory::discard(InstrumentsOff),
    })
}

/// Builds an uninstrumented in-process memory findings store.
#[must_use = "pass the constructed cache store into Linter::new or Linter::instrumented"]
pub(crate) fn build_memory_silent() -> impl KeptRun {
    build_memory(InstrumentsOff)
}

/// Builds an in-process memory findings store instrumented with `kit`.
#[must_use = "pass the constructed cache store into Linter::new or Linter::instrumented"]
pub(crate) fn build_memory<I>(kit: I) -> impl KeptRun
where
    I: Instruments,
{
    compose(QueryCacheParts {
        store: ryo_query::outbound::cache::factory::memory(kit),
    })
}

/// Builds an uninstrumented persistent file findings store at `directory`.
#[must_use = "pass the constructed cache store into Linter::new or Linter::instrumented"]
pub(crate) fn build_at_silent(directory: PathBuf) -> impl KeptRun {
    build_at(directory, InstrumentsOff)
}

/// Builds a persistent file findings store at `directory` using the running binary's build
/// identity and instrumented with `kit`.
#[must_use = "pass the constructed cache store into Linter::new or Linter::instrumented"]
pub(crate) fn build_at<I>(directory: PathBuf, kit: I) -> impl KeptRun
where
    I: Instruments,
{
    build_at_with_build(directory, CacheBuild::Running, kit)
}

/// Builds a persistent file findings store at `directory` with an explicit [`CacheBuild`] policy.
#[must_use = "pass the constructed cache store into Linter::new or Linter::instrumented"]
pub(crate) fn build_at_with_build<I>(directory: PathBuf, build: CacheBuild, kit: I) -> impl KeptRun
where
    I: Instruments,
{
    let location = CacheLocation {
        directory: CacheDirectory::from(directory.clone()),
        build,
    };
    DiskStore {
        directory,
        inner: ryo_query::outbound::cache::factory::file(location, kit),
    }
}
