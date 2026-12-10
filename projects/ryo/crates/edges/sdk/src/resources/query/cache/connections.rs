//! Filesystem boundary helpers for `query cache`: resolves canonical store paths on disk.

use crate::domain::cache::types::normalize_path_with;
use std::path::{Path, PathBuf};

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
        normalize_path_with(base, path, |candidate| std::fs::canonicalize(candidate))
    }
}
