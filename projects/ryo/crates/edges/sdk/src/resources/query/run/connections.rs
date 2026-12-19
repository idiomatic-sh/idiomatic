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

/// Maximum symlink hops followed while verifying path containment.
const MAX_SYMLINK_HOPS: usize = 40_usize;

/// Lexically normalizes `.` and `..` components on an absolute path without consulting disk.
fn normalize_lexical(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                let _popped = normalized.pop();
            }
            Component::Normal(part) => normalized.push(part),
        }
    }
    normalized
}

/// Verifies that `path` lexically stays inside `canonical_root` and that its deepest existing
/// ancestor also canonicalizes strictly beneath `canonical_root`.
fn ancestor_stays_contained(canonical_root: &Path, path: &Path) -> PathContainment {
    let normalized = normalize_lexical(path);
    if !normalized.starts_with(canonical_root) {
        return PathContainment::Escapes;
    }
    let mut ancestor = Some(normalized.as_path());
    while let Some(current) = ancestor {
        if let Ok(canon) = std::fs::canonicalize(current) {
            return if canon.starts_with(canonical_root) {
                PathContainment::Contained
            } else {
                PathContainment::Escapes
            };
        }
        ancestor = current.parent();
    }
    PathContainment::Escapes
}

/// Follows any symlinks on `current` (up to [`MAX_SYMLINK_HOPS`]), normalizing relative `..`
/// targets and verifying both lexical containment and deepest existing ancestor containment.
fn resolve_symlinks_contained(canonical_root: &Path, current: &mut PathBuf) -> PathContainment {
    for _ in 0_usize..MAX_SYMLINK_HOPS {
        let Ok(target) = std::fs::read_link(current.as_path()) else {
            return ancestor_stays_contained(canonical_root, current);
        };
        let joined = if target.is_absolute() {
            target
        } else {
            current
                .parent()
                .map_or_else(|| target.clone(), |parent| parent.join(&target))
        };
        let normalized = normalize_lexical(&joined);
        if ancestor_stays_contained(canonical_root, &normalized) == PathContainment::Escapes {
            return PathContainment::Escapes;
        }
        *current = normalized;
    }
    PathContainment::Escapes
}

/// Checks whether every component and symlink along `rel_path` beneath `canonical_root` remains
/// strictly inside `canonical_root`, including dangling relative symlinks.
fn check_symlink_containment(canonical_root: &Path, rel_path: &Path) -> PathContainment {
    let mut current = canonical_root.to_path_buf();
    for component in rel_path.components() {
        match component {
            Component::CurDir => {}
            Component::Normal(segment) => {
                current.push(segment);
                if resolve_symlinks_contained(canonical_root, &mut current)
                    == PathContainment::Escapes
                {
                    return PathContainment::Escapes;
                }
            }
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return PathContainment::Escapes;
            }
        }
    }
    ancestor_stays_contained(canonical_root, &current)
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
        if check_symlink_containment(&canonical_root, rel_path) == PathContainment::Escapes {
            return ToolMessage::from(PATH_ESCAPES_ROOT_MESSAGE.to_owned());
        }
        let full = canonical_root.join(rel_path);
        match File::open(&full) {
            Ok(_) => ToolMessage::from(CANNOT_READ_FILE_MESSAGE.to_owned()),
            Err(error) => ToolMessage::from(error.to_string()),
        }
    }
}

#[cfg(test)]
#[path = "connections_test.rs"]
mod tests;
