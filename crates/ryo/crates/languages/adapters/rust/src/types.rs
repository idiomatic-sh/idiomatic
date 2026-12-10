//! Public measurement points emitted by the Rust language provider.

use crate::domain::language::constants::{
    POINT_PROJECT_SPREAD, POINT_WALK_FINISHED, POINT_WALK_SYNTAX, POINT_WALK_TREE,
};
use ryo_language::PointName;

/// Measuring points entered by the Rust language walk and project reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RustPoint {
    /// Parsing Rust source text into the syntax tape and element table.
    WalkSyntax,
    /// Finalizing the file tree writer at the end of a file walk.
    WalkFinished,
    /// Replaying the syntax tape into the numbered file tree with classified fields.
    WalkTree,
    /// Spreading parallel project analysis jobs across the caller's worker pool.
    ProjectSpread,
}

impl From<RustPoint> for PointName {
    fn from(point: RustPoint) -> Self {
        match point {
            RustPoint::WalkSyntax => Self::from(POINT_WALK_SYNTAX),
            RustPoint::WalkFinished => Self::from(POINT_WALK_FINISHED),
            RustPoint::WalkTree => Self::from(POINT_WALK_TREE),
            RustPoint::ProjectSpread => Self::from(POINT_PROJECT_SPREAD),
        }
    }
}
