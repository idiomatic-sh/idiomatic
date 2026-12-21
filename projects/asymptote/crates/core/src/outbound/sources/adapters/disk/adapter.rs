//! The sources port, implemented with `std::fs` and BLAKE3: a path is read, stat'd, digested, or
//! located only after checking that it stays beneath the root, lexically and after following its
//! links (including broken links), so a tool cannot make asymptote inspect outside the product. A
//! file's stamp is the digest of its bytes; its state is its size and modification time, which the
//! core compares with what it recorded to decide which files to read.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use super::settings::SourcesDiskSettings;
use crate::outbound::sources::errors::SourcesError;
use crate::outbound::sources::interface::SourcesPort;
use asymptote_values::domain::manifest::types::ProductRoot;
use asymptote_values::domain::reports::constants::ABSENT;
use asymptote_values::domain::reports::types::{
    Digest, FileDigest, FileDigests, FileStat, FileState, Moment, Size, Stats,
};
use asymptote_values::domain::violations::types::{Located, RepoPath, SourceText};

/// Maximum symbolic-link expansions before stopping a cycle while resolving a non-existent path.
const MAX_SYMLINK_HOPS: usize = 40;

/// One owned path step used while expanding symbolic links on non-existent paths.
enum PathStep {
    /// A platform path prefix (such as a Windows drive or UNC prefix).
    Prefix(OsString),
    /// The filesystem root directory.
    Root,
    /// A parent-directory traversal (`..`).
    Parent,
    /// A normal path segment.
    Normal(OsString),
}

/// The outcome of resolving a repository-relative path against a product root.
enum ContainedPath {
    /// The path resolves to an existing entry beneath the canonical product root.
    Inside(PathBuf),
    /// The path escapes the product root lexically or through a link (even a broken one).
    Outside {
        /// Where the path leads outside the product.
        target: RepoPath,
    },
    /// The path stays beneath the product root, but does not resolve to an existing entry.
    Unresolved(SourcesError),
}

/// The disk sources adapter.
#[derive(Debug)]
pub(crate) struct SourcesDiskAdapter {
    /// The product it reads.
    pub settings: SourcesDiskSettings,
}

impl SourcesDiskAdapter {
    /// The adapter over the product at `root`.
    pub(crate) const fn new(root: ProductRoot) -> Self {
        Self {
            settings: SourcesDiskSettings { root },
        }
    }
}

/// `time` in nanoseconds since the Unix epoch; none before it.
fn moment(time: SystemTime) -> Option<Moment> {
    match time.duration_since(UNIX_EPOCH) {
        Ok(since) => Some(Moment(since.as_nanos())),
        Err(_) => None,
    }
}

/// Metadata state of a verified contained `file`, or `Absent` when it cannot be stat'd.
fn file_state(file: &Path) -> FileState {
    let Ok(metadata) = std::fs::metadata(file) else {
        return FileState::Absent;
    };
    let Ok(modified_time) = metadata.modified() else {
        return FileState::Absent;
    };
    let Some(modified) = moment(modified_time) else {
        return FileState::Absent;
    };
    FileState::Present {
        size: Size(metadata.len()),
        modified,
    }
}

/// Prepends the components of `path` onto `queue`, dropping current-directory `.` segments.
fn push_steps_front(queue: &mut VecDeque<PathStep>, path: &Path) {
    let steps: Vec<PathStep> = path
        .components()
        .filter_map(|component| match component {
            Component::Prefix(prefix) => Some(PathStep::Prefix(prefix.as_os_str().to_os_string())),
            Component::RootDir => Some(PathStep::Root),
            Component::CurDir => None,
            Component::ParentDir => Some(PathStep::Parent),
            Component::Normal(segment) => Some(PathStep::Normal(segment.to_os_string())),
        })
        .collect();
    for step in steps.into_iter().rev() {
        queue.push_front(step);
    }
}

/// Canonicalizes the deepest existing ancestor of `path` and re-appends any non-existent tail.
fn canonicalize_prefix(path: &Path) -> PathBuf {
    let mut tail: Vec<OsString> = Vec::new();
    let mut ancestor = path;
    loop {
        if let Ok(canonical) = ancestor.canonicalize() {
            let mut resolved = canonical;
            for segment in tail.into_iter().rev() {
                resolved.push(segment);
            }
            return resolved;
        }
        let Some(name) = ancestor.file_name() else {
            return path.to_path_buf();
        };
        tail.push(name.to_os_string());
        let Some(parent) = ancestor.parent() else {
            return path.to_path_buf();
        };
        ancestor = parent;
    }
}

/// Expands symbolic links (including broken ones) along `base.join(relative)` and canonicalizes
/// its deepest existing ancestor so containment can be checked against `base`.
fn resolve_missing(base: &Path, relative: &Path) -> PathBuf {
    let mut current = base.to_path_buf();
    let mut queue = VecDeque::new();
    push_steps_front(&mut queue, relative);
    let mut hops: usize = 0;
    while let Some(step) = queue.pop_front() {
        match step {
            PathStep::Prefix(prefix) => current = PathBuf::from(prefix),
            PathStep::Root => current.push(Component::RootDir.as_os_str()),
            PathStep::Parent => {
                let _removed = current.pop();
            }
            PathStep::Normal(segment) => {
                current.push(segment);
                let is_link = std::fs::symlink_metadata(&current)
                    .is_ok_and(|metadata| metadata.file_type().is_symlink());
                if is_link
                    && hops < MAX_SYMLINK_HOPS
                    && let Ok(target) = std::fs::read_link(&current)
                {
                    let _removed = current.pop();
                    hops += 1;
                    push_steps_front(&mut queue, &target);
                }
            }
        }
    }
    canonicalize_prefix(&current)
}

/// Resolves `path` beneath `root`, rejecting non-normal lexical components before touching the
/// filesystem and ensuring symlink targets (including broken symlinks) stay beneath `root`.
fn resolve_contained(
    root: &ProductRoot,
    cached_base: &mut Option<Result<PathBuf, std::io::Error>>,
    path: &RepoPath,
) -> ContainedPath {
    let relative = Path::new(&*path.0);
    if !relative
        .components()
        .all(|component| matches!(component, Component::Normal(_)))
    {
        return ContainedPath::Outside {
            target: path.clone(),
        };
    }
    let base = match cached_base.get_or_insert_with(|| Path::new(&*root.0).canonicalize()) {
        Ok(base) => base.as_path(),
        Err(error) => {
            return ContainedPath::Unresolved(SourcesError::Unreadable {
                path: path.0.to_string(),
                reason: error.to_string(),
            });
        }
    };
    match base.join(relative).canonicalize() {
        Ok(file) if file.starts_with(base) => ContainedPath::Inside(file),
        Ok(file) => ContainedPath::Outside {
            target: RepoPath(file.display().to_string().into()),
        },
        Err(error) => {
            let resolved = resolve_missing(base, relative);
            if resolved.starts_with(base) {
                ContainedPath::Unresolved(SourcesError::Unreadable {
                    path: path.0.to_string(),
                    reason: error.to_string(),
                })
            } else {
                ContainedPath::Outside {
                    target: RepoPath(resolved.display().to_string().into()),
                }
            }
        }
    }
}

impl SourcesPort for SourcesDiskAdapter {
    fn read(&self, path: &RepoPath) -> Result<SourceText, SourcesError> {
        let mut cached_base = None;
        let file = match resolve_contained(&self.settings.root, &mut cached_base, path) {
            ContainedPath::Inside(file) => file,
            ContainedPath::Outside { .. } => {
                return Err(SourcesError::Outside {
                    path: path.0.to_string(),
                });
            }
            ContainedPath::Unresolved(error) => return Err(error),
        };
        // A file is decoded lossily, so a byte that is no UTF-8 elsewhere in it keeps a line's key.
        std::fs::read(file)
            .map(|bytes| SourceText(String::from_utf8_lossy(&bytes).into()))
            .map_err(|error| SourcesError::Unreadable {
                path: path.0.to_string(),
                reason: error.to_string(),
            })
    }

    fn stats(&self, paths: &[RepoPath]) -> Stats {
        let mut cached_base = None;
        // Taken before any file is looked at: a write after it is modified no earlier than this, less a tick.
        let taken = moment(SystemTime::now()).unwrap_or_default();
        let files = paths
            .iter()
            .map(|path| {
                let state = match resolve_contained(&self.settings.root, &mut cached_base, path) {
                    ContainedPath::Inside(file) => file_state(&file),
                    ContainedPath::Outside { .. } | ContainedPath::Unresolved(_) => {
                        FileState::Absent
                    }
                };
                FileStat {
                    path: path.clone(),
                    state,
                }
            })
            .collect();
        Stats { files, taken }
    }

    fn digests(&self, paths: &[RepoPath]) -> FileDigests {
        let mut cached_base = None;
        FileDigests(
            paths
                .iter()
                .map(|path| {
                    let digest =
                        match resolve_contained(&self.settings.root, &mut cached_base, path) {
                            ContainedPath::Inside(file) => std::fs::read(file).map_or_else(
                                |_| Digest(ABSENT.into()),
                                |bytes| Digest(blake3::hash(&bytes).to_hex().as_str().into()),
                            ),
                            ContainedPath::Outside { .. } | ContainedPath::Unresolved(_) => {
                                Digest(ABSENT.into())
                            }
                        };
                    FileDigest {
                        path: path.clone(),
                        digest,
                    }
                })
                .collect(),
        )
    }

    fn locate(&self, path: &RepoPath) -> Located {
        let mut cached_base = None;
        match resolve_contained(&self.settings.root, &mut cached_base, path) {
            ContainedPath::Inside(_) | ContainedPath::Unresolved(_) => Located::Inside,
            ContainedPath::Outside { target } => Located::Outside(target),
        }
    }
}
