//! The `language` service: free functions named by verb over the domain's types, with no IO and
//! no ports. It says which files are go: its sources, and the `go.mod` of a module, read for what it requires.

use super::constants::{EXTENSION, MODULE_BASENAME, PATH_SEPARATOR};
use super::types::GoFileKind;
use ryo_language::{Recognition, SourcePath};

/// Which of the language's files `path` names: a source ending in the language's extension, a module's `go.mod`, or neither.
#[must_use = "returns which Go file category the path matches"]
pub(crate) fn file_of(path: SourcePath<'_>) -> GoFileKind {
    let raw = <&str>::from(path);
    if raw.ends_with(EXTENSION) {
        GoFileKind::Source
    } else if raw.rsplit(PATH_SEPARATOR).next() == Some(MODULE_BASENAME) {
        GoFileKind::Module
    } else {
        GoFileKind::Other
    }
}

/// Whether `path` names a file the language reads: a go source or a module's `go.mod`.
#[must_use = "returns whether Go recognizes the source path"]
pub(crate) fn reads(path: SourcePath<'_>) -> Recognition {
    match file_of(path) {
        GoFileKind::Source | GoFileKind::Module => Recognition::Reads,
        GoFileKind::Other => Recognition::Declines,
    }
}
