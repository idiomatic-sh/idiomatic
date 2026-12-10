//! Internal measurement points emitted by the CSS language provider.

use crate::domain::language::constants::{POINT_WALK_FINISHED, POINT_WALK_SYNTAX};
use ryo_language::PointName;

/// Measuring points entered by the CSS language walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CssPoint {
    /// Parsing CSS source text into the numbered file tree.
    WalkSyntax,
    /// Finalizing the file tree writer at the end of a file walk.
    WalkFinished,
}

impl From<CssPoint> for PointName {
    fn from(point: CssPoint) -> Self {
        match point {
            CssPoint::WalkSyntax => Self::from(POINT_WALK_SYNTAX),
            CssPoint::WalkFinished => Self::from(POINT_WALK_FINISHED),
        }
    }
}
