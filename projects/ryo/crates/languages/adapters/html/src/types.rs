//! Crate-private measurement points emitted by the HTML language provider.

use crate::domain::language::constants::{POINT_WALK_FINISHED, POINT_WALK_SYNTAX};
use ryo_language::PointName;

/// Measuring points entered by the HTML language walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HtmlPoint {
    /// Parsing HTML source text into the numbered file tree.
    WalkSyntax,
    /// Finalizing the file tree writer at the end of a file walk.
    WalkFinished,
}

impl From<HtmlPoint> for PointName {
    fn from(point: HtmlPoint) -> Self {
        match point {
            HtmlPoint::WalkSyntax => Self::from(POINT_WALK_SYNTAX),
            HtmlPoint::WalkFinished => Self::from(POINT_WALK_FINISHED),
        }
    }
}
