//! Filesystem boundary helpers for `query cache`.

use super::constants::{SKIP_DOT, SKIP_SEPARATOR};
use crate::domain::cache::types as cache_types;
use ryo_language::author::types::FilePath;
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
        let absolute = cache_types::resolve_absolute(base, path)?;
        if let Ok(canon) = std::fs::canonicalize(&absolute) {
            return Some(canon);
        }
        let lexical = cache_types::lexically_normalize(&absolute);
        if let Ok(canon) = std::fs::canonicalize(&lexical) {
            return Some(canon);
        }
        for candidate in cache_types::ancestor_candidates(&lexical) {
            if let Ok(mut canon_parent) = std::fs::canonicalize(candidate.ancestor) {
                for segment in candidate.suffix {
                    canon_parent.push(segment);
                }
                return Some(canon_parent);
            }
        }
        Some(lexical)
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
