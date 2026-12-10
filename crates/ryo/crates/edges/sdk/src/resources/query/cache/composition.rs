//! Cache adapter wiring, canonical store-directory walk-skip computation, and schema checks.

use super::schemas::{CacheDirectorySchema, CacheDirectorySchemaError};
use crate::domain::cache::types::KeptRun;
use instrumentation::{Instruments, Off as InstrumentsOff};
use ryo_language::{FilePath, RootPath};
use ryo_query::outbound::cache::types::{
    CacheBuild, CacheDirectory, CacheFailure, CacheLocation, Kept,
};
use ryo_query::{CacheError, CachePort, SkippedDirectories, WorkerCount};
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

/// Canonical leading dot written into root-relative walk-skip entries.
const SKIP_DOT: char = '.';

/// Canonical path separator written into root-relative walk-skip entries.
const SKIP_SEPARATOR: char = '/';

/// Diagnostic used when a caller passes an empty path to `cache::at` or `cache::at_with`.
const EMPTY_CACHE_DIRECTORY_MESSAGE: &str = "cache directory path must not be empty";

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
        if self.directory.as_os_str().is_empty() {
            return SkippedDirectories(Vec::new());
        }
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

/// Lexically removes `.` and `..` components from an absolute path.
fn lexically_normalize(absolute: &Path) -> PathBuf {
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
    parts
}

/// Resolves `path` to its canonical filesystem path when it or an ancestor exists on disk,
/// falling back to lexical normalization against the current working directory.
///
/// Trying `fs::canonicalize` before lexical collapse preserves POSIX symlink-then-`..` semantics
/// when the path exists, while ancestor canonicalization handles store directories that have not
/// yet been created beneath a symlinked root (e.g. `/tmp` -> `/private/tmp`).
pub(crate) fn canonical_or_lexical(path: &Path) -> Option<PathBuf> {
    if path.as_os_str().is_empty() {
        return None;
    }
    let absolute = std::path::absolute(path).ok()?;
    if let Ok(canon) = std::fs::canonicalize(&absolute) {
        return Some(canon);
    }
    let lexical = lexically_normalize(&absolute);
    if let Ok(canon) = std::fs::canonicalize(&lexical) {
        return Some(canon);
    }
    let mut tail: Vec<OsString> = Vec::new();
    let mut cursor = lexical.as_path();
    while let Some(parent) = cursor.parent() {
        let Some(name) = cursor.file_name() else {
            break;
        };
        tail.push(name.to_os_string());
        if let Ok(mut canon_parent) = std::fs::canonicalize(parent) {
            for segment in tail.into_iter().rev() {
                canon_parent.push(segment);
            }
            return Some(canon_parent);
        }
        cursor = parent;
    }
    Some(lexical)
}

/// Computes the `./`-prefixed root-relative skip path when `store` lies strictly beneath `root`,
/// or `None` when `store` is equal to, above, or outside `root` or contains non-UTF-8 components.
pub(super) fn store_skip(store: &Path, root: &Path) -> Option<FilePath> {
    let (Some(store), Some(root)) = (canonical_or_lexical(store), canonical_or_lexical(root))
    else {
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
    build_off_with(InstrumentsOff)
}

/// Builds a discard findings store instrumented with `kit`.
#[must_use = "pass the constructed cache store into query::run or Linter::instrumented"]
pub(crate) fn build_off_with<I>(kit: I) -> impl KeptRun
where
    I: Instruments,
{
    compose(QueryCacheParts {
        store: ryo_query::outbound::cache::factory::discard(kit),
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

/// Builds a persistent file findings store at `directory` with an explicit [`CacheBuild`] policy,
/// validating `directory` through [`CacheDirectorySchema`].
#[must_use = "pass the constructed cache store into Linter::new or Linter::instrumented"]
pub(crate) fn build_at_with_build<I>(directory: PathBuf, build: CacheBuild, kit: I) -> impl KeptRun
where
    I: Instruments,
{
    let (checked_dir, effective_build) =
        match PathBuf::try_from(CacheDirectorySchema { path: directory }) {
            Ok(valid_dir) => (valid_dir, build),
            Err(CacheDirectorySchemaError::Empty) => (
                PathBuf::new(),
                CacheBuild::Unavailable(CacheFailure::from(EMPTY_CACHE_DIRECTORY_MESSAGE)),
            ),
        };
    let location = CacheLocation {
        directory: CacheDirectory::from(checked_dir.clone()),
        build: effective_build,
    };
    DiskStore {
        directory: checked_dir,
        inner: ryo_query::outbound::cache::factory::file(location, kit),
    }
}
