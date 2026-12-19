//! Edge-boundary filesystem canonicalization and missing-contribution probe for `query run`.

use crate::domain::cache::types as cache_types;
use core::num::NonZeroUsize;
use ryo_engine::missing::interface::MissingServicePort;
use ryo_language::author::types::{FilePath, RootPath, ToolMessage};
use ryo_table::table::types::Count;
use std::path::{Path, PathBuf};

/// Queries the host's available logical parallelism, defaulting to `1` if unavailable.
#[must_use = "cap worker pools to host parallelism"]
pub(crate) fn host_parallelism() -> Count {
    let raw = std::thread::available_parallelism().map_or(1_usize, NonZeroUsize::get);
    Count::from(raw.max(1_usize))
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

/// Edge-boundary filesystem connections for `query run`.
#[derive(Clone, Debug, Default)]
pub(crate) struct QueryRunConnections {
    /// Working directory captured when connections were opened.
    cwd: WorkingDir,
}

/// Opens the filesystem connections for `query run`.
#[must_use = "pass QueryRunConnections into run root resolution"]
pub(crate) fn connect() -> QueryRunConnections {
    let cwd = match std::env::current_dir() {
        Ok(dir) => WorkingDir::Known(dir),
        Err(_err) => WorkingDir::Unknown,
    };
    QueryRunConnections { cwd }
}

impl QueryRunConnections {
    /// Canonicalizes `path` against the captured working directory, returning `None` when `path`
    /// is empty or non-UTF-8.
    pub(crate) fn canonical_root_key(&self, path: &Path) -> Option<RootPath> {
        let _utf8 = path.to_str()?;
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
        let resolved = if let Ok(canon) = std::fs::canonicalize(&absolute) {
            canon
        } else {
            let lexical = cache_types::lexically_normalize(&absolute);
            if let Ok(canon) = std::fs::canonicalize(&lexical) {
                canon
            } else {
                let mut found = None;
                for candidate in cache_types::ancestor_candidates(&lexical) {
                    if let Ok(mut canon_parent) = std::fs::canonicalize(candidate.ancestor) {
                        for segment in candidate.suffix {
                            canon_parent.push(segment);
                        }
                        found = Some(canon_parent);
                        break;
                    }
                }
                found.unwrap_or(lexical)
            }
        };
        let utf8 = resolved.to_str()?;
        Some(RootPath::from(utf8.to_owned()))
    }
}

/// Canonicalizes `path` into a UTF-8 [`RootPath`] key when `path` is valid UTF-8 and non-empty.
pub(crate) fn canonical_root_key(path: &Path) -> Option<RootPath> {
    connect().canonical_root_key(path)
}

/// Root-accurate [`MissingServicePort`] resolver probing the originating repository root directly.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct MissingContributionService;

impl MissingServicePort for MissingContributionService {
    fn missing_contribution(&self, root: &RootPath, path: &FilePath) -> ToolMessage {
        let full = Path::new(root.as_ref()).join(path.as_ref());
        match std::fs::metadata(&full) {
            Ok(meta) if meta.is_file() => {
                ToolMessage::from(format!("{} was not included in the run", path.as_ref()))
            }
            Ok(_) => ToolMessage::from(format!("{} is not a regular file", path.as_ref())),
            Err(error) => ToolMessage::from(format!("{}: {error}", path.as_ref())),
        }
    }
}

#[cfg(test)]
#[path = "connections_test.rs"]
mod tests;
