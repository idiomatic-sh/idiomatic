//! Measurement points emitted by the TypeScript language provider.

use crate::domain::language::constants::{
    POINT_WALK_FINISHED, POINT_WALK_RECOGNIZE, POINT_WALK_SYNTAX,
};
use ryo_language::PointName;

/// Measuring points entered by the TypeScript language walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TypescriptPoint {
    /// Parsing TypeScript or JavaScript source text and writing the file tree.
    Syntax,
    /// Finalizing the file tree writer at the end of a file walk.
    Finished,
    /// Searching embedded host markup (such as Vue or Svelte) for script blocks.
    Recognize,
}

impl From<TypescriptPoint> for PointName {
    fn from(point: TypescriptPoint) -> Self {
        match point {
            TypescriptPoint::Syntax => Self::from(POINT_WALK_SYNTAX),
            TypescriptPoint::Finished => Self::from(POINT_WALK_FINISHED),
            TypescriptPoint::Recognize => Self::from(POINT_WALK_RECOGNIZE),
        }
    }
}
