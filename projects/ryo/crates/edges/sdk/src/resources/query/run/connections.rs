//! Edge-boundary filesystem canonicalization and missing-contribution probe for `query run`.

use super::constants::{CANNOT_READ_FILE_MESSAGE, PATH_ESCAPES_ROOT_MESSAGE};
use crate::domain::cache::types as cache_types;
use core::num::NonZeroUsize;
use ryo_engine::missing::interface::MissingServicePort;
use ryo_language::author::types::{FilePath, RootPath, ToolMessage};
use ryo_table::table::types::Count;
use std::collections::VecDeque;
use std::ffi::OsString;
use std::fs::File;
use std::io::ErrorKind;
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

/// One owned path step processed by the POSIX symlink-resolving containment walker.
enum QueueStep {
    /// `.` current directory step.
    CurDir,
    /// `..` parent directory step.
    ParentDir,
    /// Normal path segment.
    Normal(OsString),
}

/// Whether the component walker has crossed into a non-existent suffix beneath `canonical_root`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ExistenceState {
    /// All resolved components so far exist on disk.
    Existing,
    /// A missing component was reached; remaining steps are checked strictly against `canonical_root`.
    Missing,
}

/// Prepends all relative components of `path` onto the front of `queue` in forward traversal order.
fn prepend_relative_steps(queue: &mut VecDeque<QueueStep>, path: &Path) -> PathContainment {
    let mut steps = Vec::new();
    for component in path.components() {
        match component {
            Component::CurDir => steps.push(QueueStep::CurDir),
            Component::ParentDir => steps.push(QueueStep::ParentDir),
            Component::Normal(segment) => steps.push(QueueStep::Normal(segment.to_os_string())),
            Component::RootDir | Component::Prefix(_) => return PathContainment::Escapes,
        }
    }
    for step in steps.into_iter().rev() {
        queue.push_front(step);
    }
    PathContainment::Contained
}

/// Resolves a symlink target relative to `current` (already popped to the symlink's parent) and
/// pushes its remaining steps onto `queue`, failing closed if an absolute target leaves `canonical_root`.
fn expand_symlink_target(
    canonical_root: &Path,
    current: &mut PathBuf,
    queue: &mut VecDeque<QueueStep>,
    target: &Path,
) -> PathContainment {
    if !target.is_absolute() {
        return prepend_relative_steps(queue, target);
    }
    if let Ok(rest) = target.strip_prefix(canonical_root) {
        *current = canonical_root.to_path_buf();
        return prepend_relative_steps(queue, rest);
    }
    if let Ok(canon_target) = std::fs::canonicalize(target)
        && canon_target.starts_with(canonical_root)
    {
        *current = canon_target;
        return PathContainment::Contained;
    }
    PathContainment::Escapes
}

/// Resolves `rel_path` beneath `canonical_root` using a POSIX component-queue walker that expands
/// every symlink before evaluating subsequent `..` segments, returning `None` if any step escapes
/// `canonical_root`, exceeds [`MAX_SYMLINK_HOPS`], or encounters a non-`NotFound` metadata error.
fn resolve_contained_path(canonical_root: &Path, rel_path: &Path) -> Option<PathBuf> {
    let mut queue = VecDeque::new();
    if prepend_relative_steps(&mut queue, rel_path) == PathContainment::Escapes {
        return None;
    }
    let mut current = canonical_root.to_path_buf();
    let mut existence = ExistenceState::Existing;
    let mut hops = 0_usize;
    while let Some(step) = queue.pop_front() {
        match step {
            QueueStep::CurDir => {}
            QueueStep::ParentDir => {
                if !current.pop() || !current.starts_with(canonical_root) {
                    return None;
                }
            }
            QueueStep::Normal(segment) => {
                current.push(&segment);
                if existence == ExistenceState::Existing {
                    match std::fs::symlink_metadata(&current) {
                        Ok(meta) if meta.file_type().is_symlink() => {
                            hops = hops.saturating_add(1_usize);
                            if hops > MAX_SYMLINK_HOPS {
                                return None;
                            }
                            let Ok(target) = std::fs::read_link(&current) else {
                                return None;
                            };
                            let _popped = current.pop();
                            if expand_symlink_target(
                                canonical_root,
                                &mut current,
                                &mut queue,
                                &target,
                            ) == PathContainment::Escapes
                            {
                                return None;
                            }
                        }
                        Ok(_) => {}
                        Err(err) if err.kind() == ErrorKind::NotFound => {
                            existence = ExistenceState::Missing;
                        }
                        Err(_) => return None,
                    }
                }
            }
        }
    }
    current.starts_with(canonical_root).then_some(current)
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
        let Some(resolved) = resolve_contained_path(&canonical_root, rel_path) else {
            return ToolMessage::from(PATH_ESCAPES_ROOT_MESSAGE.to_owned());
        };
        match File::open(&resolved) {
            Ok(_) => ToolMessage::from(CANNOT_READ_FILE_MESSAGE.to_owned()),
            Err(error) => ToolMessage::from(error.to_string()),
        }
    }
}

#[cfg(test)]
#[path = "connections_test.rs"]
mod tests;
