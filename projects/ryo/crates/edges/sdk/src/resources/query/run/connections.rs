//! Edge-boundary filesystem canonicalization and missing-contribution probe for `query run`.

use super::constants::{CANNOT_READ_FILE_MESSAGE, EMPTY_ROOT_MESSAGE, PATH_ESCAPES_ROOT_MESSAGE};
use crate::domain::cache::types as cache_types;
use core::num::NonZeroUsize;
use ryo_engine::missing::interface::MissingServicePort;
use ryo_language::author::types::{FilePath, RootPath, ToolMessage};
use ryo_query::inbound::use_cases::query::errors::QueryError;
use ryo_query::inbound::use_cases::query::types::{
    BatchQueryRequest, FailedPort, ProjectRepository, QueryCorpus, QueryDiagnostic,
};
use ryo_table::table::types::Count;
use std::collections::VecDeque;
use std::ffi::OsString;
use std::fs::File;
use std::io::{Error as IoError, ErrorKind};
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
    /// A missing canonical key can fall back to the workflow. An invalid traversal cannot.
    pub(crate) fn canonical_root_key(
        &self,
        path: &Path,
    ) -> Result<Option<RootPath>, QueryDiagnostic> {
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
        if path.to_str().is_none() {
            return Ok(None);
        }
        // Check the original prefixes before joining. A verbatim Windows base can
        // normalize parent steps during the join itself.
        for prefix in path.ancestors() {
            if prefix.components().next_back() == Some(Component::ParentDir)
                && let Some(parent) = prefix.parent()
                && !parent.as_os_str().is_empty()
                && !cache_types::resolve_absolute(base, parent).is_some_and(|dir| dir.is_dir())
            {
                return Err(QueryDiagnostic::from(
                    IoError::from(ErrorKind::NotFound).to_string(),
                ));
            }
        }
        let Some(absolute) = cache_types::resolve_absolute(base, path) else {
            return Ok(None);
        };
        let Ok(canonical) = std::fs::canonicalize(absolute) else {
            return Ok(None);
        };
        Ok(canonical
            .to_str()
            .map(|text| RootPath::from(text.to_owned())))
    }
}

/// Rewrite a resolved disk root, preserving unresolvable paths for workflow diagnostics.
pub(crate) fn prepare_root(path: &mut PathBuf) -> Result<Option<RootPath>, QueryDiagnostic> {
    if path.as_os_str().is_empty() {
        return Err(QueryDiagnostic::from(EMPTY_ROOT_MESSAGE));
    }
    let key = connect().canonical_root_key(path)?;
    if let Some(root) = &key {
        *path = PathBuf::from(root.as_ref());
    }
    Ok(key)
}

/// Resolve both disk paths before selecting a cache exclusion or dispatching a request.
pub(crate) fn prepare_request(
    request: &mut BatchQueryRequest,
) -> Result<Option<RootPath>, QueryDiagnostic> {
    if matches!(request.corpus, QueryCorpus::Given(_)) || request.root.to_str().is_none() {
        return Ok(None);
    }
    let key = prepare_root(&mut request.root)?;
    if let ProjectRepository::Disk(root) = &mut request.project.authority.repository {
        let _repository = prepare_root(root)?;
    }
    Ok(key)
}

/// Preserve the corpus port on single-request and tabular refusals.
pub(crate) fn corpus_error(reason: QueryDiagnostic) -> QueryError {
    QueryError::Io {
        what: FailedPort::Corpus,
        reason: reason.0,
    }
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

/// Outcome of strict POSIX symlink-resolving traversal beneath `canonical_root`.
enum ResolveOutcome {
    /// Resolved path (or its first missing component) stays strictly beneath `canonical_root`.
    Contained(PathBuf),
    /// Traversal attempted to step past a non-directory entry (POSIX `ENOTDIR`).
    NotADirectory,
    /// Traversal escaped `canonical_root`, exceeded symlink hops, or failed metadata checks.
    Escapes,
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
        && let Ok(rest) = canon_target.strip_prefix(canonical_root)
    {
        *current = canonical_root.to_path_buf();
        return prepend_relative_steps(queue, rest);
    }
    PathContainment::Escapes
}

/// Resolves `rel_path` beneath `canonical_root` using strict POSIX component-by-component traversal:
/// expands symlinks before evaluating subsequent `..`, stops immediately on the first missing
/// component (never traversing `missing/..`), and stops immediately with `NotADirectory` when
/// stepping past a non-directory entry (`file/..`, `file/.`, `file/sub`).
fn resolve_contained_path(canonical_root: &Path, rel_path: &Path) -> ResolveOutcome {
    let mut queue = VecDeque::new();
    if prepend_relative_steps(&mut queue, rel_path) == PathContainment::Escapes {
        return ResolveOutcome::Escapes;
    }
    let mut current = canonical_root.to_path_buf();
    let mut hops = 0_usize;
    while let Some(step) = queue.pop_front() {
        match step {
            QueueStep::CurDir => {}
            QueueStep::ParentDir => {
                if !current.pop() || !current.starts_with(canonical_root) {
                    return ResolveOutcome::Escapes;
                }
            }
            QueueStep::Normal(segment) => {
                current.push(&segment);
                match std::fs::symlink_metadata(&current) {
                    Ok(meta) if meta.file_type().is_symlink() => {
                        hops = hops.saturating_add(1_usize);
                        if hops > MAX_SYMLINK_HOPS {
                            return ResolveOutcome::Escapes;
                        }
                        let Ok(target) = std::fs::read_link(&current) else {
                            return ResolveOutcome::Escapes;
                        };
                        let _popped = current.pop();
                        if expand_symlink_target(canonical_root, &mut current, &mut queue, &target)
                            == PathContainment::Escapes
                        {
                            return ResolveOutcome::Escapes;
                        }
                    }
                    Ok(meta) if !meta.file_type().is_dir() && !queue.is_empty() => {
                        return ResolveOutcome::NotADirectory;
                    }
                    Ok(_) => {}
                    Err(err) if err.kind() == ErrorKind::NotFound => {
                        return ResolveOutcome::Contained(current);
                    }
                    Err(_) => return ResolveOutcome::Escapes,
                }
            }
        }
    }
    if current.starts_with(canonical_root) {
        ResolveOutcome::Contained(current)
    } else {
        ResolveOutcome::Escapes
    }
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
        match resolve_contained_path(&canonical_root, rel_path) {
            ResolveOutcome::Contained(resolved) => match File::open(&resolved) {
                Ok(_) => ToolMessage::from(CANNOT_READ_FILE_MESSAGE.to_owned()),
                Err(error) => ToolMessage::from(error.to_string()),
            },
            ResolveOutcome::NotADirectory => {
                ToolMessage::from(IoError::from(ErrorKind::NotADirectory).to_string())
            }
            ResolveOutcome::Escapes => ToolMessage::from(PATH_ESCAPES_ROOT_MESSAGE.to_owned()),
        }
    }
}

#[cfg(test)]
#[path = "connections_test.rs"]
mod tests;
