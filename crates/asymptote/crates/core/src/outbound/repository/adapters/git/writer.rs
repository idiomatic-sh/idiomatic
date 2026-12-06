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
    let relative = absolute
        .strip_prefix(top)
        .map_err(|error| RepositoryError::Failed {
            reason: format!(
                "file '{}' is outside repository '{}': {error}",
                path.display(),
                top.display()
            ),
        })?;
    if relative.as_os_str().is_empty() {
        return Err(RepositoryError::Failed {
            reason: format!("expected a file below '{}'", top.display()),
        });
    }
    Ok(relative.to_path_buf())
}

/// A Git pathname uses slash separators, even on Windows.
fn git_name(path: &Path) -> std::ffi::OsString {
    path.components()
        .map(Component::as_os_str)
        .collect::<Vec<_>>()
        .join(std::ffi::OsStr::new(super::constants::SEPARATOR))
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
        if name
            .as_encoded_bytes()
            .iter()
            .any(|byte| GLOB_BYTES.contains(byte))
            && path.symlink_metadata().is_err()
        {
            let text = std::str::from_utf8(name.as_encoded_bytes()).map_err(|error| {
                RepositoryError::Failed {
                    reason: format!("invalid glob '{}': {error}", path.display()),
                }
            })?;
            globs.push(format!(":(top,glob){text}"));
        } else {
            let _new = names.insert(name.as_encoded_bytes().to_vec());
        }
    }
    if !globs.is_empty() {
        let args = ENUMERATE_FILES
            .into_iter()
            .chain(matches!(head, Head::Commit(_)).then_some(WITH_HEAD))
            .chain([super::constants::PATHS])
            .chain(globs.iter().map(String::as_str))
            .collect();
        let listed = completed(at, &GitArguments(args), None, GitQuery::TargetPaths)?;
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
            _ => {}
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
