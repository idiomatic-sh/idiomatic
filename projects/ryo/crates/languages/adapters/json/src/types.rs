//! Public measurement points emitted by the JSON language provider.

use crate::domain::language::constants::{POINT_WALK_FINISHED, POINT_WALK_SYNTAX};
use ryo_language::PointName;

/// Measuring points entered by the JSON language walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JsonPoint {
    /// Parsing JSON/JSONC source text and writing its tree into the file tree writer.
    WalkSyntax,
    /// Finalizing the file tree writer at the end of a file walk.
    WalkFinished,
}

impl From<JsonPoint> for PointName {
    fn from(point: JsonPoint) -> Self {
        match point {
            JsonPoint::WalkSyntax => Self::from(POINT_WALK_SYNTAX),
            JsonPoint::WalkFinished => Self::from(POINT_WALK_FINISHED),
        }
    }
}
