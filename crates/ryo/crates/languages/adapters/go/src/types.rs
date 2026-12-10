//! Public measurement points emitted by the Go language provider.

use crate::domain::language::constants::{POINT_WALK_FINISHED, POINT_WALK_SYNTAX, POINT_WALK_TREE};
use ryo_language::PointName;

/// Measuring points entered by the Go language walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoPoint {
    /// Parsing Go source or `go.mod` text and writing its syntax elements into the tree writer.
    WalkSyntax,
    /// Finalizing the file tree writer at the end of a file walk.
    WalkFinished,
    /// Classifying written element field roles across the syntax tree.
    WalkTree,
}

impl From<GoPoint> for PointName {
    fn from(point: GoPoint) -> Self {
        match point {
            GoPoint::WalkSyntax => Self::from(POINT_WALK_SYNTAX),
            GoPoint::WalkFinished => Self::from(POINT_WALK_FINISHED),
            GoPoint::WalkTree => Self::from(POINT_WALK_TREE),
        }
    }
}
