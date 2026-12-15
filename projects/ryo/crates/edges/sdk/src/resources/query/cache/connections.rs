//! Filesystem boundary helpers for `query cache`: resolves canonical store paths on disk.
use super::constants::{SKIP_DOT, SKIP_SEPARATOR};
use crate::domain::cache::types as cache_types;
use instrumentation::Instruments;
use ryo_language::FilePath;
use ryo_query::outbound::cache::interface::CacheOutboundPort;
use std::path::{Path, PathBuf};

/// A selected store constructor. Opening consumes all of its configuration.
pub(crate) trait CacheOpenerServicePort {
    /// Recorder selected for the adapter.
    type Kit: Instruments;
    /// Return the caller's recorder for measured memory-cache construction.
    fn memory_meter(&self) -> Option<Self::Kit>;
    /// Construct the configured adapter once.
    fn open(self) -> impl CacheOutboundPort;
}

/// Working directory captured at `connect()` time.
#[derive(Clone, Debug, Default)]
enum WorkingDir {
    /// Working directory read successfully at `connect()`.
    Known(PathBuf),
    /// Working directory could not be read at `connect()`.
    #[default]
    Unknown,
}

/// Edge-boundary filesystem path resolver for `query cache`.
#[derive(Clone, Debug, Default)]
pub(crate) struct QueryCacheConnections {
    /// Current working directory captured when connections were opened.
    cwd: WorkingDir,
}

/// Opens the filesystem path resolver for `query cache`.
#[must_use = "pass QueryCacheConnections into cache composition"]
pub(crate) fn connect() -> QueryCacheConnections {
    let cwd = match std::env::current_dir() {
        Ok(dir) => WorkingDir::Known(dir),
        Err(_err) => WorkingDir::Unknown,
    };
    QueryCacheConnections { cwd }
}

impl QueryCacheConnections {
    /// Resolves `path` to its canonical filesystem path when it or an ancestor exists on disk,
    /// falling back to lexical normalization against the working directory captured at connect.
    pub(crate) fn canonical_or_lexical(&self, path: &Path) -> Option<PathBuf> {
        let fallback;
        let base = match &self.cwd {
            WorkingDir::Known(dir) => Some(dir.as_path()),
            WorkingDir::Unknown => {
                if let Ok(dir) = std::env::current_dir() {
                    fallback = dir;
                    Some(fallback.as_path())
                } else {
                    None
                }
            }
        };
        cache_types::normalize_path_with(base, path, |candidate| std::fs::canonicalize(candidate))
    }

    /// Return the root-relative skip path of a proper UTF-8 descendant.
    pub(super) fn store_skip(&self, store: &Path, root: &Path) -> Option<FilePath> {
        let (Some(store), Some(root)) = (
            self.canonical_or_lexical(store),
            self.canonical_or_lexical(root),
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
}

#[cfg(test)]
#[path = "connections_test.rs"]
mod tests;
