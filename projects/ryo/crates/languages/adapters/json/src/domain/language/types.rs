//! Path components shared by JSON recognition and dialect selection.

use ryo_language::author::types::SourcePath;

/// Final component of a repository-relative source path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FileName<'a>(pub &'a str);

impl<'a> From<SourcePath<'a>> for FileName<'a> {
    fn from(path: SourcePath<'a>) -> Self {
        let raw = <&str>::from(path);
        Self(raw.rsplit('/').next().unwrap_or(raw))
    }
}
