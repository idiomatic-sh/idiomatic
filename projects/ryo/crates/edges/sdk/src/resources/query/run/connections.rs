//! Edge-boundary filesystem canonicalization and missing-contribution probe for `query run`.

use super::constants::{CANNOT_READ_FILE_MESSAGE, PATH_ESCAPES_ROOT_MESSAGE};
use crate::domain::cache::types as cache_types;
use core::num::NonZeroUsize;
use ryo_engine::missing::interface::MissingServicePort;
use ryo_language::author::types::{FilePath, RootPath, ToolMessage};
use ryo_table::table::types::Count;
use std::fs::File;
use std::path::{Component, Path, PathBuf};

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
    /// Strictly canonicalizes an existing filesystem path against the captured working directory,
    /// returning `None` when `path` is empty, non-UTF-8, or cannot be resolved on disk (never
    /// lexically collapsing `..` across missing path components).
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
        let Ok(canonical) = std::fs::canonicalize(&absolute) else {
            return None;
        };
        let utf8 = canonical.to_str()?;
        Some(RootPath::from(utf8.to_owned()))
    }
}

/// Strictly canonicalizes an existing `path` into a UTF-8 [`RootPath`] without lexical `..` collapse.
pub(crate) fn canonical_root_key(path: &Path) -> Option<RootPath> {
    connect().canonical_root_key(path)
}

/// Whether [`MissingContributionService`] may probe the physical filesystem.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MissingProbeMode {
    /// Physical disk corpus: open contained relative paths beneath `root` to report OS open errors.
    Disk,
    /// In-memory `GivenOnly` corpus: never touch the physical filesystem.
    GivenOnly,
}

/// Root-accurate [`MissingServicePort`] resolver honoring path containment and `GivenOnly` isolation.
#[derive(Clone, Copy, Debug)]
pub(crate) struct MissingContributionService {
    /// Whether filesystem probing is permitted for this pipeline instance.
    mode: MissingProbeMode,
}

impl MissingContributionService {
    /// Builds a disk-probing [`MissingContributionService`] enforcing strict root containment.
    #[must_use = "pass MissingContributionService into project_collect::factory::new"]
    pub(crate) const fn disk() -> Self {
        Self {
            mode: MissingProbeMode::Disk,
        }
    }

    /// Builds a zero-disk-I/O [`MissingContributionService`] for `Corpus::Given` execution.
    #[must_use = "pass MissingContributionService into project_collect::factory::new"]
    pub(crate) const fn given_only() -> Self {
        Self {
            mode: MissingProbeMode::GivenOnly,
        }
    }
}

/// Whether a relative path stays strictly beneath its repository root.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PathContainment {
    /// Path has at least one normal segment and no parent/root/prefix traversal.
    Contained,
    /// Path is empty or attempts to escape its repository root.
    Escapes,
}

/// Validates that `relative` contains only normal/current-dir components (no `..`, root, or prefix).
fn check_contained_relative(relative: &Path) -> PathContainment {
    let mut state = PathContainment::Escapes;
    for component in relative.components() {
        match component {
            Component::Normal(_) => state = PathContainment::Contained,
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return PathContainment::Escapes;
            }
        }
    }
    state
}

/// Checks whether `full` (and its symlink targets or deepest existing ancestor) remains strictly
/// beneath `canonical_root`.
fn check_symlink_containment(canonical_root: &Path, full: &Path) -> PathContainment {
    if let Ok(canon_full) = std::fs::canonicalize(full) {
        return if canon_full.starts_with(canonical_root) {
            PathContainment::Contained
        } else {
            PathContainment::Escapes
        };
    }
    if let Ok(link_target) = std::fs::read_link(full) {
        let resolved = if link_target.is_absolute() {
            link_target
        } else {
            full.parent()
                .map_or_else(|| link_target.clone(), |parent| parent.join(&link_target))
        };
        if let Some(normalized) = cache_types::resolve_absolute(None, &resolved)
            && !normalized.starts_with(canonical_root)
        {
            return PathContainment::Escapes;
        }
        if !resolved.starts_with(canonical_root) {
            return PathContainment::Escapes;
        }
    }
    let mut ancestor = full.parent();
    while let Some(dir) = ancestor {
        if let Ok(canon_dir) = std::fs::canonicalize(dir) {
            return if canon_dir.starts_with(canonical_root) {
                PathContainment::Contained
            } else {
                PathContainment::Escapes
            };
        }
        ancestor = dir.parent();
    }
    PathContainment::Escapes
}

impl MissingServicePort for MissingContributionService {
    fn missing_contribution(&self, root: &RootPath, path: &FilePath) -> ToolMessage {
        if self.mode == MissingProbeMode::GivenOnly {
            return ToolMessage::from(CANNOT_READ_FILE_MESSAGE.to_owned());
        }
        let root_str = root.as_ref();
        let rel_path = Path::new(path.as_ref());
        if root_str.is_empty() || check_contained_relative(rel_path) == PathContainment::Escapes {
            return ToolMessage::from(PATH_ESCAPES_ROOT_MESSAGE.to_owned());
        }
        let Ok(canonical_root) = std::fs::canonicalize(root_str) else {
            return ToolMessage::from(PATH_ESCAPES_ROOT_MESSAGE.to_owned());
        };
        let full = canonical_root.join(rel_path);
        if check_symlink_containment(&canonical_root, &full) == PathContainment::Escapes {
            return ToolMessage::from(PATH_ESCAPES_ROOT_MESSAGE.to_owned());
        }
        match File::open(&full) {
            Ok(_) => ToolMessage::from(CANNOT_READ_FILE_MESSAGE.to_owned()),
            Err(error) => ToolMessage::from(error.to_string()),
        }
    }
}

#[cfg(test)]
#[path = "connections_test.rs"]
mod tests;
