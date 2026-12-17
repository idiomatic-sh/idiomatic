//! The types of the `language` concept: plain data, public fields and derives, with no constructor and no inherent impl.

use super::constants::{EXTENSION, MODULE_BASENAME, PATH_SEPARATOR};
use ryo_language::author::types::SourcePath;
/// Which of the language's files a path names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GoFileKind {
    /// A go source, read with the go grammar.
    Source,
    /// A module's `go.mod`, read for its directives as `golang.org/x/mod/modfile` reads them.
    Module,
    /// Neither: the language declines it.
    Other,
}

impl From<SourcePath<'_>> for GoFileKind {
    fn from(path: SourcePath<'_>) -> Self {
        let raw = <&str>::from(path);
        if raw.ends_with(EXTENSION) {
            GoFileKind::Source
        } else if raw.rsplit(PATH_SEPARATOR).next() == Some(MODULE_BASENAME) {
            GoFileKind::Module
        } else {
            GoFileKind::Other
        }
    }
}
