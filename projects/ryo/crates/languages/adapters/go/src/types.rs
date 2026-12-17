//! Measurement points emitted by the Go language provider.

use crate::domain::language::constants::{POINT_WALK_FINISHED, POINT_WALK_SYNTAX, POINT_WALK_TREE};
use ryo_language::PointName;
/// Measuring points entered by the Go language walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GoPoint {
    /// Parsing Go source or `go.mod` text and writing its syntax elements into the tree writer.
    Syntax,
    /// Finalizing the file tree writer at the end of a file walk.
    Finished,
    /// Classifying written element field roles across the syntax tree.
    Tree,
}

impl From<GoPoint> for PointName {
    fn from(point: GoPoint) -> Self {
        match point {
            GoPoint::Syntax => Self::from(POINT_WALK_SYNTAX),
            GoPoint::Finished => Self::from(POINT_WALK_FINISHED),
            GoPoint::Tree => Self::from(POINT_WALK_TREE),
        }
    }
}

/// Dispatch manifest readers for the Go project model.
pub(crate) struct GoManifests;

/// Worker-selected string access shared between names and module readers.
pub(crate) struct GoStringReaders<'a, T, D> {
    /// Borrowed until the independent readers have been assembled.
    pub(crate) tokens: &'a T,
    /// Decoder shared by the readers.
    pub(crate) literals: D,
}

/// Measurement policies for a worker and its separately observed row projections.
pub(crate) struct ReaderKits<I, K> {
    /// File-level instrumentation.
    pub(crate) worker: I,
    /// Measurement of the independently replayable projections.
    pub(crate) projection: K,
}
