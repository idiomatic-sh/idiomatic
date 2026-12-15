//! Packed answer rows reported for one rule in one file.

use ryo_table::table::schema::Shape;
use ryo_table::table::types::AnswerLocation;
use ryo_table::table::types::CellWord;

/// One kept answer row with its typed cells and separate source location.
#[derive(Clone, Debug)]
pub(crate) struct LocatedAnswer {
    /// Typed cell words adopted directly from the caller.
    pub words: Box<[CellWord]>,
    /// Line and column location reported beside the row.
    pub location: AnswerLocation,
}

/// The packed rows a rule reports for a file (`Send + Sync`).
/// Read through `StoredReadServicePort`, the last two `Number` columns are the row's line and column.
#[derive(Debug)]
pub(crate) struct AnswerReader {
    /// Declared answer column shape (excluding trailing location columns).
    pub(super) shape: Shape,
    /// Sealed located answer rows.
    pub(super) rows: Box<[LocatedAnswer]>,
}

/// A writer of a rule's packed answer rows.
#[derive(Debug)]
pub(crate) struct AnswerRowsWriter {
    /// Declared answer column shape.
    pub(super) shape: Shape,
    /// Accumulated located answer rows before sealing.
    pub(super) rows: Vec<LocatedAnswer>,
}
