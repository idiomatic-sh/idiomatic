//! Filesystem boundary helpers for `query cache`: resolves canonical store paths on disk.

use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

/// Working directory captured at `connect()` time.
#[derive(Clone, Debug, Default)]
enum WorkingDir {
    /// Working directory read successfully at `connect()`.
    Known(PathBuf),
    /// Working directory could not be read at `connect()`.
    #[default]
    Unknown,
}

/// Edge-boundary filesystem path resolver for `query cache`.
#[derive(Clone, Debug, Default)]
pub(crate) struct QueryCacheConnections {
    /// Current working directory captured when connections were opened.
    cwd: WorkingDir,
}

/// Opens the filesystem path resolver for `query cache`.
#[must_use = "pass QueryCacheConnections into cache composition"]
pub(crate) fn connect() -> QueryCacheConnections {
    let cwd = match std::env::current_dir() {
        Ok(dir) => WorkingDir::Known(dir),
        Err(_err) => WorkingDir::Unknown,
    };
    QueryCacheConnections { cwd }
}

impl QueryCacheConnections {
    /// Resolves `path` to its canonical filesystem path when it or an ancestor exists on disk,
    /// falling back to lexical normalization against the working directory captured at connect.
    pub(crate) fn canonical_or_lexical(&self, path: &Path) -> Option<PathBuf> {
        let base = match &self.cwd {
            WorkingDir::Known(dir) => Some(dir.as_path()),
            WorkingDir::Unknown => None,
        };
        canonical_or_lexical(base, path)
    }
}

/// Lexically removes `.` and `..` components from an absolute path.
fn lexically_normalize(absolute: &Path) -> PathBuf {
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

/// Resolves `path` to its canonical filesystem path when it or an ancestor exists on disk,
/// falling back to lexical normalization against `cwd` (or the current working directory).
fn canonical_or_lexical(cwd: Option<&Path>, path: &Path) -> Option<PathBuf> {
    if path.as_os_str().is_empty() {
        return None;
    }
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else if let Some(base) = cwd {
        base.join(path)
    } else {
        let Ok(abs) = std::path::absolute(path) else {
            return None;
        };
        abs
    };
    if let Ok(canon) = std::fs::canonicalize(&absolute) {
        return Some(canon);
    }
    let lexical = lexically_normalize(&absolute);
    if let Ok(canon) = std::fs::canonicalize(&lexical) {
        return Some(canon);
    }
    let mut tail: Vec<OsString> = Vec::new();
    let mut cursor = lexical.as_path();
    while let Some(parent) = cursor.parent() {
        let Some(name) = cursor.file_name() else {
            break;
        };
        tail.push(name.to_os_string());
        if let Ok(mut canon_parent) = std::fs::canonicalize(parent) {
            for segment in tail.into_iter().rev() {
                canon_parent.push(segment);
            }
            return Some(canon_parent);
        }
        cursor = parent;
    }
    Some(lexical)
}
