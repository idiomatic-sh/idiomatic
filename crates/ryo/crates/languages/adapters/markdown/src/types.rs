//! Crate-private measurement points emitted by the Markdown language provider.

use crate::domain::language::constants::{POINT_WALK_FINISHED, POINT_WALK_SYNTAX};
use ryo_language::PointName;

/// Measuring points entered by the Markdown language walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MarkdownPoint {
    /// Parsing Markdown source text into the file tree.
    WalkSyntax,
    /// Finalizing the file tree writer at the end of a file walk.
    WalkFinished,
}

impl From<MarkdownPoint> for PointName {
    fn from(point: MarkdownPoint) -> Self {
        match point {
            MarkdownPoint::WalkSyntax => Self::from(POINT_WALK_SYNTAX),
            MarkdownPoint::WalkFinished => Self::from(POINT_WALK_FINISHED),
        }
    }
}
