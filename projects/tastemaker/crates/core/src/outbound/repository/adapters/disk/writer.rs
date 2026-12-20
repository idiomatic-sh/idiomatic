//! Disk traversal and symlink-guarded path validation helpers for the disk repository adapter.

use std::io::{Error, ErrorKind};
use std::path::{Component, Path};

use super::constants::{
    BACKSLASH, ESCAPES_ROOT, GIT, NOT_UTF8, NUL, PARENT, SEPARATOR, SYMLINK_REFUSED, WALK_POISONED,
    WALK_THREADS,
};
use super::types::{Kept, PathState};
use crate::outbound::repository::errors::RepositoryError;
use crate::outbound::repository::types::Walk;
use tastemaker_values::domain::files::types::{DirectoryName, SkippedDirectory};
use tastemaker_values::domain::paths::service::normalize;
use tastemaker_values::domain::paths::types::{PathText, RepoPath};

/// Refuses a repository path containing NUL, root, prefix, backslash, or `..` segments.
pub(super) fn check_repo_path(path: &RepoPath) -> Result<(), Error> {
    let text = &*path.0;
    let invalid = text.contains(NUL)
        || text.contains(BACKSLASH)
        || text.starts_with(SEPARATOR)
        || Path::new(text).has_root()
        || text.split(SEPARATOR).any(|segment| segment == PARENT)
        || Path::new(text).components().any(|component| {
            matches!(
                component,
                Component::Prefix(_) | Component::RootDir | Component::ParentDir
            )
        });
    if invalid {
        return Err(Error::new(ErrorKind::PermissionDenied, ESCAPES_ROOT));
    }
    Ok(())
}

/// Inspects every component of `path` beneath `root` using `symlink_metadata`, never following symbolic links.
pub(super) fn inspect_path(root: &Path, path: &RepoPath) -> Result<PathState, Error> {
    check_repo_path(path)?;
    let segments: Vec<&str> = path
        .0
        .split(SEPARATOR)
        .filter(|segment| !segment.is_empty())
        .collect();
    if segments.is_empty() {
        return match std::fs::symlink_metadata(root) {
            Ok(meta) => Ok(PathState::Existing(meta)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(PathState::Missing {
                deepest: root.to_path_buf(),
                error,
            }),
            Err(error) => Err(error),
        };
    }
    let mut cursor = root.to_path_buf();
    let last = segments.len().saturating_sub(1);
    for (index, segment) in segments.into_iter().enumerate() {
        let prev = cursor.clone();
        cursor.push(segment);
        match std::fs::symlink_metadata(&cursor) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Ok(if index < last {
                        PathState::AncestorSymlink
                    } else {
                        PathState::LeafSymlink
                    });
                }
                if index == last {
                    return Ok(PathState::Existing(meta));
                }
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Ok(PathState::Missing {
                    deepest: prev,
                    error,
                });
            }
            Err(error) => return Err(error),
        }
    }
    Err(Error::from(ErrorKind::NotFound))
}

/// Verifies that an existing path on disk canonically remains beneath `root`.
pub(super) fn verify_contained(root: &Path, existing: &Path) -> Result<(), Error> {
    let canonical_root = std::fs::canonicalize(root)?;
    let canonical_target = std::fs::canonicalize(existing)?;
    if !canonical_target.starts_with(&canonical_root) {
        return Err(Error::new(ErrorKind::PermissionDenied, ESCAPES_ROOT));
    }
    Ok(())
}

/// Refusal error for a symbolic link encountered during path access.
pub(super) fn symlink_refused() -> Error {
    Error::new(ErrorKind::PermissionDenied, SYMLINK_REFUSED)
}

/// Configure the parallel walk with the repository exclusions.
fn parallel_walk(
    start: &Path,
    skipped: Vec<SkippedDirectory>,
    store: DirectoryName,
) -> ignore::WalkParallel {
    let threads = std::thread::available_parallelism()
        .map_or(1, std::num::NonZeroUsize::get)
        .min(WALK_THREADS);
    ignore::WalkBuilder::new(start)
        .follow_links(false)
        .threads(threads)
        .hidden(false)
        .parents(true)
        .require_git(true)
        .git_global(false)
        .filter_entry(move |entry| {
            let name = entry.file_name();
            name != GIT
                && !(entry.file_type().is_some_and(|kind| kind.is_dir())
                    && (name == &*store.0 || skipped.iter().any(|skip| name == &*skip.name.0)))
        })
        .build_parallel()
}

/// Walks `start` beneath `root` without following symbolic links, skipping `.git`, `store`, and `skipped`.
pub(super) fn walk_tree(
    root: &Path,
    start: &Path,
    skipped: Vec<SkippedDirectory>,
    store: DirectoryName,
) -> Result<Walk, RepositoryError> {
    let walker = parallel_walk(start, skipped, store);
    let found = std::sync::Mutex::new(Walk::default());
    let failed = std::sync::Mutex::new(None);
    let shown = start.display().to_string();
    walker.run(|| {
        let shown = shown.clone();
        let mut own = Kept {
            walk: Walk::default(),
            failure: None,
            into: &found,
            failed: &failed,
        };
        Box::new(move |entry| {
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    own.failure = Some(RepositoryError::Read {
                        path: shown.clone(),
                        reason: error.to_string(),
                    });
                    return ignore::WalkState::Quit;
                }
            };
            let relative = match entry.path().strip_prefix(root) {
                Ok(relative) => relative,
                Err(error) => {
                    own.failure = Some(RepositoryError::Read {
                        path: entry.path().display().to_string(),
                        reason: error.to_string(),
                    });
                    return ignore::WalkState::Quit;
                }
            };
            let Some(relative_text) = relative.to_str() else {
                own.failure = Some(RepositoryError::Read {
                    path: entry.path().display().to_string(),
                    reason: NOT_UTF8.to_owned(),
                });
                return ignore::WalkState::Quit;
            };
            let path = match normalize(PathText(relative_text)) {
                Ok(normalized) => normalized,
                Err(error) => {
                    own.failure = Some(RepositoryError::Read {
                        path: entry.path().display().to_string(),
                        reason: error.to_string(),
                    });
                    return ignore::WalkState::Quit;
                }
            };
            if let Some(kind) = entry.file_type() {
                #[expect(
                    clippy::filetype_is_file,
                    reason = "a walk lists regular files only: a fifo, socket or device is no file to read, and `!is_dir` would list what a read blocks on"
                )]
                let regular = kind.is_file();
                match (regular, kind.is_dir(), kind.is_symlink()) {
                    (true, _, _) => own.walk.files.push(path),
                    (false, true, _) => own.walk.directories.push(path),
                    (false, false, true) => own.walk.links.push(path),
                    (false, false, false) => {}
                }
            }
            ignore::WalkState::Continue
        })
    });
    let Ok(Walk {
        mut files,
        mut directories,
        mut links,
    }) = found.into_inner()
    else {
        return Err(RepositoryError::Read {
            path: shown,
            reason: WALK_POISONED.to_owned(),
        });
    };
    let Ok(failure) = failed.into_inner() else {
        return Err(RepositoryError::Read {
            path: shown,
            reason: WALK_POISONED.to_owned(),
        });
    };
    if let Some(failure) = failure {
        return Err(failure);
    }
    files.sort();
    directories.sort();
    links.sort();
    Ok(Walk {
        files,
        directories,
        links,
    })
}
