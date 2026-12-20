//! Pure path normalization helpers shared between the SDK's `cache` and `run` edge connections.

use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

/// Resolves `path` to an absolute path against `base` when relative, returning `None` if `path`
/// is empty or relative without a base directory.
pub(crate) fn resolve_absolute(base: Option<&Path>, path: &Path) -> Option<PathBuf> {
    if path.as_os_str().is_empty() {
        return None;
    }
    if path.is_absolute() {
        Some(path.to_path_buf())
    } else {
        Some(base?.join(path))
    }
}

/// Lexically removes `.` and resolves `..` components from an absolute path without filesystem I/O.
pub(crate) fn lexically_normalize(absolute: &Path) -> PathBuf {
    let mut parts = PathBuf::new();
    for part in absolute.components() {
        match part {
            Component::ParentDir => {
                let _popped = parts.pop();
            }
            Component::CurDir => {}
            kept @ (Component::Prefix(_) | Component::RootDir | Component::Normal(_)) => {
                parts.push(kept);
            }
        }
    }
    parts
}

/// One ancestor directory paired with the trailing path segments stripped to reach it.
pub(crate) struct AncestorCandidate<'a> {
    /// Existing or candidate ancestor directory.
    pub(crate) ancestor: &'a Path,
    /// Trailing segments from `ancestor` down to the original lexical path, in order.
    pub(crate) suffix: Vec<OsString>,
}

/// Lists ancestors of `lexical` from nearest parent upward alongside the suffix segments needed to
/// reconstruct the full path after canonicalizing that ancestor.
pub(crate) fn ancestor_candidates(lexical: &Path) -> Vec<AncestorCandidate<'_>> {
    let mut result = Vec::new();
    let mut tail: Vec<OsString> = Vec::new();
    let mut cursor = lexical;
    while let Some(parent) = cursor.parent() {
        let Some(name) = cursor.file_name() else {
            break;
        };
        tail.push(name.to_os_string());
        let suffix = tail.iter().rev().cloned().collect();
        result.push(AncestorCandidate {
            ancestor: parent,
            suffix,
        });
        cursor = parent;
    }
    result
}

/// Directory hosting on-disk `.ryopack` rule packs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PackCacheDirectory(pub PathBuf);

impl From<PathBuf> for PackCacheDirectory {
    fn from(value: PathBuf) -> Self {
        Self(value)
    }
}
