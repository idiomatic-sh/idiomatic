//! The `KeptRun` port that connects a caller-chosen findings store to SDK composition.

use ryo_language::RootPath;
use ryo_query::outbound::cache::types::{CachePersistence, Kept};
use ryo_query::outbound::load::types::PackCachePolicy;
use ryo_query::{CacheError, CachePort, Message, SkippedDirectories, WorkerCount};
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

/// Lexically removes `.` and resolves `..` components from an absolute path without filesystem I/O.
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

/// Resolves `path` to its canonical filesystem path via `canonicalize` when it or an ancestor
/// exists on disk, falling back to lexical normalization against `base`.
pub(crate) fn normalize_path_with(
    base: Option<&Path>,
    path: &Path,
    canonicalize: impl Fn(&Path) -> std::io::Result<PathBuf>,
) -> Option<PathBuf> {
    if path.as_os_str().is_empty() {
        return None;
    }
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        base?.join(path)
    };
    if let Ok(canon) = canonicalize(&absolute) {
        return Some(canon);
    }
    let lexical = lexically_normalize(&absolute);
    if let Ok(canon) = canonicalize(&lexical) {
        return Some(canon);
    }
    let mut tail: Vec<OsString> = Vec::new();
    let mut cursor = lexical.as_path();
    while let Some(parent) = cursor.parent() {
        let Some(name) = cursor.file_name() else {
            break;
        };
        tail.push(name.to_os_string());
        if let Ok(mut canon_parent) = canonicalize(parent) {
            for segment in tail.into_iter().rev() {
                canon_parent.push(segment);
            }
            return Some(canon_parent);
        }
        cursor = parent;
    }
    Some(lexical)
}

/// Findings store supplied by the caller to `Linter::new` and `Linter::instrumented`.
///
/// The three built-in adapters (`cache::off`, `cache::memory`, and `cache::at`) implement this
/// trait; a caller may also implement it for a custom store.
pub trait KeptRun: CachePort {
    /// Returns the directories a disk walk beneath `root` must skip for this store.
    fn skipped(&self, root: &RootPath) -> SkippedDirectories;

    /// Returns the worker count permitted for closed cross-file project spreads.
    fn closed_workers(&self, workers: WorkerCount) -> WorkerCount;

    /// Returns the on-disk rule pack cache policy backed by this store.
    fn pack_cache(&self) -> PackCachePolicy;
}

/// Findings store that keeps nothing or keeps in memory, skipping no repository directory and
/// preserving the caller's closed-spread worker count.
#[derive(Debug)]
pub(crate) struct InProcessStore<C> {
    /// Underlying cache port adapter.
    inner: C,
}

impl<C> InProcessStore<C> {
    /// Wraps an in-process [`CachePort`] adapter as a [`KeptRun`] store.
    #[must_use = "pass InProcessStore into SDK composition or return to the caller"]
    pub(crate) const fn new(inner: C) -> Self {
        Self { inner }
    }
}

impl<C: CachePort> CachePort for InProcessStore<C> {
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

impl<C: CachePort> KeptRun for InProcessStore<C> {
    fn skipped(&self, _root: &RootPath) -> SkippedDirectories {
        SkippedDirectories(Vec::new())
    }

    fn closed_workers(&self, workers: WorkerCount) -> WorkerCount {
        workers
    }

    fn pack_cache(&self) -> PackCachePolicy {
        PackCachePolicy::Disabled
    }
}

/// Shareable handle wrapping a caller-supplied [`KeptRun`] so corpus walks and query execution
/// consult the same store instance without requiring `C: Clone`, while remembering any
/// [`CacheError::Unidentified`] failure observed at store open for REQ-SDK-9 enforcement.
#[derive(Debug)]
pub(crate) struct SharedKeptRun<C> {
    /// Caller-supplied findings store.
    inner: Arc<C>,
    /// Retained display text of an [`CacheError::Unidentified`] refusal observed during `read()`.
    unidentified: Arc<Mutex<Option<Message>>>,
}

impl<C> SharedKeptRun<C> {
    /// Wraps `cache` in a shared handle for composition.
    #[must_use = "pass the shared cache handle into SDK composition"]
    pub(crate) fn new(cache: C) -> Self {
        Self {
            inner: Arc::new(cache),
            unidentified: Arc::new(Mutex::new(None)),
        }
    }
}

/// Reports a failed store identity check across the shared handles of one linter.
pub(crate) trait CacheIdentity: Send + Sync {
    /// The error message recorded when opening the store, if any.
    #[must_use = "check whether cache build identification failed"]
    fn unidentified_reason(&self) -> Option<Message>;
}

impl<C: Send + Sync> CacheIdentity for SharedKeptRun<C> {
    /// Returns the formatted [`CacheError::Unidentified`] message if the store failed build
    /// identification during lookup.
    fn unidentified_reason(&self) -> Option<Message> {
        self.unidentified
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl<C> Clone for SharedKeptRun<C> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
            unidentified: Arc::clone(&self.unidentified),
        }
    }
}

impl<C: CachePort> CachePort for SharedKeptRun<C> {
    fn persistence(&self) -> CachePersistence {
        self.inner.persistence()
    }

    fn read(&self) -> Result<Kept, CacheError> {
        let result = self.inner.read();
        if let Err(err) = &result
            && matches!(err, CacheError::Unidentified { .. })
        {
            let mut slot = self
                .unidentified
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if slot.is_none() {
                *slot = Some(Message::from(err.to_string()));
            }
        }
        result
    }

    fn keep(&self, updates: &Kept) -> Result<(), CacheError> {
        self.inner.keep(updates)
    }
}

impl<C: KeptRun> KeptRun for SharedKeptRun<C> {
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
