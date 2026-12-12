//! Resolve caller paths and serialize the resulting concrete filenames to Git's index-info protocol.

use std::collections::BTreeSet;
use std::io::{Seek as _, Write as _};
use std::path::{Component, Path, PathBuf};

use super::connection::completed;
use super::constants::{ENUMERATE_FILES, GLOB_BYTES, WITH_HEAD};
use crate::outbound::repository::errors::RepositoryError;
use crate::outbound::repository::types::{GitArguments, GitQuery, Printed};
use asymptote_values::domain::manifest::types::ProductRoot;
use asymptote_values::domain::renames::types::Head;

/// Resolve the argv spelling without canonicalizing the leaf: deleted paths still have an owner.
fn relative(top: &Path, path: &Path) -> Result<PathBuf, RepositoryError> {
    let mut absolute = PathBuf::new();
    for component in path.components() {
        if component == Component::ParentDir {
            let _popped = absolute.pop();
        } else {
            absolute.push(component);
        }
    }
    // Preserve Git symlink names within the worktree. When the caller used another spelling of
    // the repository itself, resolve its existing directory prefix, never the possibly deleted leaf.
    let relative = if let Ok(relative) = absolute.strip_prefix(top) {
        relative.to_path_buf()
    } else {
        let actual_top = dunce::canonicalize(top).map_err(|error| RepositoryError::Failed {
            reason: error.to_string(),
        })?;
        let mut local_path = None;
        for ancestor in absolute.ancestors().skip(usize::from(!absolute.is_dir())) {
            let resolved = match dunce::canonicalize(ancestor) {
                Ok(resolved) => resolved,
                Err(error)
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                    ) =>
                {
                    continue;
                }
                Err(error) => {
                    return Err(RepositoryError::Failed {
                        reason: error.to_string(),
                    });
                }
            };
            if let Ok(local) = resolved.strip_prefix(&actual_top) {
                let suffix =
                    absolute
                        .strip_prefix(ancestor)
                        .map_err(|error| RepositoryError::Failed {
                            reason: error.to_string(),
                        })?;
                local_path = Some(local.join(suffix));
                break;
            }
        }
        local_path.ok_or_else(|| RepositoryError::Failed {
            reason: format!(
                "file '{}' is outside repository '{}'",
                path.display(),
                top.display()
            ),
        })?
    };
    Ok(relative)
}

/// A Git pathname uses slash separators, even on Windows.
fn git_name(path: &Path) -> std::ffi::OsString {
    path.components()
        .map(Component::as_os_str)
        .collect::<Vec<_>>()
        .join(std::ffi::OsStr::new(super::constants::SEPARATOR))
}

/// Ask Git for concrete matching paths in the index, HEAD, and nonignored working files.
fn expand(
    at: &ProductRoot,
    head: &Head,
    patterns: &GitArguments<'_>,
) -> Result<std::process::Output, RepositoryError> {
    let args = ENUMERATE_FILES
        .into_iter()
        .chain(matches!(head, Head::Commit(_)).then_some(WITH_HEAD))
        .chain([super::constants::PATHS])
        .chain(patterns.0.iter().copied())
        .collect();
    completed(at, &GitArguments(args), None, GitQuery::TargetPaths)
}

/// Existing literal filenames take precedence over glob syntax. Other patterns are expanded by Git against
/// tracked files, staged deletions and nonignored untracked files before any tool glob is consulted.
pub(super) fn filenames(
    at: &ProductRoot,
    files: &[PathBuf],
    object: &Printed,
    head: &Head,
) -> Result<std::fs::File, RepositoryError> {
    let io_error = |error: std::io::Error| RepositoryError::Failed {
        reason: error.to_string(),
    };
    let mut names = BTreeSet::new();
    let mut globs = Vec::new();
    for path in files {
        let name = git_name(&relative(Path::new(&*at.0), path)?);
        let bytes = name.as_encoded_bytes();
        let metadata = match path.symlink_metadata() {
            Ok(meta) => Some(meta),
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                ) =>
            {
                None
            }
            Err(error) => return Err(io_error(error)),
        };
        let directory = metadata.as_ref().is_some_and(std::fs::Metadata::is_dir);
        if directory || metadata.is_none() {
            let text = std::str::from_utf8(bytes).map_err(|error| RepositoryError::Failed {
                reason: format!("invalid path pattern '{}': {error}", path.display()),
            })?;
            let literal = format!(":(top,literal){text}");
            if directory {
                globs.push(literal);
                continue;
            }
            // Removed directories and files can still be supplied literally; Git retains their names at HEAD.
            let exact = expand(at, head, &GitArguments(vec![&literal]))?;
            if !exact.stdout.is_empty() {
                names.extend(
                    exact
                        .stdout
                        .split(|byte| *byte == 0)
                        .filter(|entry| !entry.is_empty())
                        .map(<[u8]>::to_vec),
                );
                continue;
            }
            if bytes.iter().any(|byte| GLOB_BYTES.contains(byte)) {
                globs.push(format!(":(top,glob){text}"));
                continue;
            }
        }
        let _new = names.insert(bytes.to_vec());
    }
    if !globs.is_empty() {
        let patterns = GitArguments(globs.iter().map(String::as_str).collect());
        let listed = expand(at, head, &patterns)?;
        names.extend(
            listed
                .stdout
                .split(|byte| *byte == 0)
                .filter(|name| !name.is_empty())
                .map(<[u8]>::to_vec),
        );
    }
    let mut records = tempfile::tempfile().map_err(io_error)?;
    for name in names {
        write!(records, "100644 {}\t", object.0.trim()).map_err(io_error)?;
        records.write_all(&name).map_err(io_error)?;
        records.write_all(&[0]).map_err(io_error)?;
    }
    records.rewind().map_err(io_error)?;
    Ok(records)
}

/// Restore the identity of a HEAD file removed only from the index. Ordinary discovery would
/// overlook it when its name is ignored, even though its bytes on disk still match HEAD.
pub(super) fn include_restored(at: &ProductRoot, index: &Path) -> Result<(), RepositoryError> {
    let io_error = |error: std::io::Error| RepositoryError::Failed {
        reason: error.to_string(),
    };
    let removed = completed(
        at,
        &GitArguments(super::constants::REMOVED_PATHS.to_vec()),
        Some(index),
        GitQuery::Command,
    )?;
    let mut list = tempfile::tempfile().map_err(io_error)?;
    for name in removed
        .stdout
        .split(|byte| *byte == 0)
        .filter(|name| !name.is_empty())
    {
        let path = Path::new(&*at.0).join(super::schemas::wire_path(name)?);
        match path.symlink_metadata() {
            Ok(metadata) if !metadata.is_dir() => {
                list.write_all(name).map_err(io_error)?;
                list.write_all(&[0]).map_err(io_error)?;
            }
            Err(error)
                if error.kind() != std::io::ErrorKind::NotFound
                    && error.kind() != std::io::ErrorKind::NotADirectory =>
            {
                return Err(io_error(error));
            }
            Ok(_) | Err(_) => {}
        }
    }
    if list.stream_position().map_err(io_error)? > 0 {
        list.rewind().map_err(io_error)?;
        drop(super::connection::completed_with_input(
            at,
            &GitArguments(super::constants::RESTORED_PATHS.to_vec()),
            Some(index),
            GitQuery::Command,
            list.into(),
        )?);
    }
    Ok(())
}

/// A one-use index contains exactly the paths the caller supplied, even for a deleted or ignored file.
/// It stores names only; no file contents or objects are written to the repository.
pub(super) fn explicit_index(
    top: &Path,
    files: &[PathBuf],
    index: &Path,
    head: &Head,
) -> Result<(), RepositoryError> {
    let at = ProductRoot(top.to_string_lossy().into_owned().into());
    let object = super::connection::git(&at, &GitArguments(super::constants::EMPTY_BLOB.to_vec()))?;
    let records = filenames(&at, files, &object, head)?;
    drop(super::connection::completed_with_input(
        &at,
        &GitArguments(super::constants::LOAD_FILENAMES.to_vec()),
        Some(index),
        GitQuery::Command,
        records.into(),
    )?);
    Ok(())
}
