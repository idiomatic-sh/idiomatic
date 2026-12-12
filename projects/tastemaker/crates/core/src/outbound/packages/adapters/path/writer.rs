//! Filesystem containment validation and directory traversal helpers for the local path packages adapter.

use std::path::{Component, Path};

use super::constants::{BACKSLASH, ESCAPES_ROOT, NOT_UTF8, NUL, PARENT, SEPARATOR};
use super::types::ContainedPath;
use crate::outbound::packages::errors::PackagesError;
use crate::outbound::packages::types::PackageFile;
use tastemaker_values::domain::packages::types::PackageRoot;

/// Verifies that `relative` is a safe relative path without NUL, root, prefix, backslash, or `..` segments.
pub(super) fn validate_relative(relative: &PackageFile) -> Result<(), PackagesError> {
    let text = &*relative.0;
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
        return Err(PackagesError::Read {
            path: text.to_owned(),
            reason: ESCAPES_ROOT.to_owned(),
        });
    }
    Ok(())
}

/// Resolves `relative` under `directory` on disk, verifying canonical containment within `directory`.
/// Returns `Ok(None)` when the target does not exist on disk and all existing ancestors remain within `directory`.
pub(super) fn contained(
    directory: &PackageRoot,
    relative: &PackageFile,
) -> Result<Option<ContainedPath>, PackagesError> {
    validate_relative(relative)?;
    let root = Path::new(&*directory.0);
    let target = root.join(&*relative.0);
    let canonical_root = match std::fs::canonicalize(root) {
        Ok(canonical) => canonical,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(PackagesError::Read {
                path: target.display().to_string(),
                reason: error.to_string(),
            });
        }
    };
    match std::fs::canonicalize(&target) {
        Ok(canonical_target) => {
            if !canonical_target.starts_with(&canonical_root) {
                return Err(PackagesError::Read {
                    path: target.display().to_string(),
                    reason: ESCAPES_ROOT.to_owned(),
                });
            }
            Ok(Some(ContainedPath {
                root: canonical_root,
                target: canonical_target,
            }))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let mut cursor = target.parent();
            while let Some(ancestor) = cursor {
                match std::fs::canonicalize(ancestor) {
                    Ok(canonical_ancestor) => {
                        if !canonical_ancestor.starts_with(&canonical_root) {
                            return Err(PackagesError::Read {
                                path: target.display().to_string(),
                                reason: ESCAPES_ROOT.to_owned(),
                            });
                        }
                        break;
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                        cursor = ancestor.parent();
                    }
                    Err(err) => {
                        return Err(PackagesError::Read {
                            path: target.display().to_string(),
                            reason: err.to_string(),
                        });
                    }
                }
            }
            Ok(None)
        }
        Err(error) => Err(PackagesError::Read {
            path: target.display().to_string(),
            reason: error.to_string(),
        }),
    }
}

/// Each entry of the directory at `path`, its kind read and its name UTF-8: none when there is no such directory, and a
/// failure for one that cannot be listed, an entry whose kind cannot be read and a name that is not UTF-8, which would
/// otherwise be left out unseen.
pub(super) fn listed(path: &Path) -> Result<Vec<std::fs::DirEntry>, PackagesError> {
    let failed = |at: &Path, reason: &dyn std::fmt::Display| PackagesError::Read {
        path: at.display().to_string(),
        reason: reason.to_string(),
    };
    let entries = match std::fs::read_dir(path) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(failed(path, &error)),
    };
    entries
        .map(|entry| {
            let entry = entry.map_err(|error| failed(path, &error))?;
            let _kind: std::fs::FileType = entry
                .file_type()
                .map_err(|error| failed(&entry.path(), &error))?;
            if entry.file_name().to_str().is_none() {
                return Err(failed(&entry.path(), &NOT_UTF8));
            }
            Ok(entry)
        })
        .collect()
}
