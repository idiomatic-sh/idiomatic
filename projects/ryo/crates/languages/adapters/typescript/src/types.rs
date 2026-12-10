//! Public measurement points emitted by the TypeScript language provider.

use crate::domain::language::constants::{
    POINT_WALK_FINISHED, POINT_WALK_RECOGNIZE, POINT_WALK_SYNTAX,
};
use ryo_language::PointName;

/// Measuring points entered by the TypeScript language walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TypescriptPoint {
    /// Parsing TypeScript or JavaScript source text and writing the file tree.
    WalkSyntax,
    /// Finalizing the file tree writer at the end of a file walk.
    WalkFinished,
    /// Searching embedded host markup (such as Vue or Svelte) for script blocks.
    WalkRecognize,
}

impl From<TypescriptPoint> for PointName {
    fn from(point: TypescriptPoint) -> Self {
        match point {
            TypescriptPoint::WalkSyntax => Self::from(POINT_WALK_SYNTAX),
            TypescriptPoint::WalkFinished => Self::from(POINT_WALK_FINISHED),
            TypescriptPoint::WalkRecognize => Self::from(POINT_WALK_RECOGNIZE),
        }
    }
}
