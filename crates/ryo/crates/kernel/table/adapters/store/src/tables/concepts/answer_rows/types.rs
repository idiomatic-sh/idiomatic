//! Packed answer rows reported for one rule in one file.

use ryo_table::{AnswerLocation, CellWord, Shape};

/// One kept answer row with its typed cells and separate source location.
#[derive(Clone, Debug)]
pub(crate) struct LocatedAnswer {
    /// Typed cell words adopted directly from the caller.
    pub words: Box<[CellWord]>,
    /// Line and column location reported beside the row.
    pub location: AnswerLocation,
}

/// Internal storage of sealed answer rows.
#[derive(Debug)]
pub(super) struct AnswerRowsStorage {
    /// Declared answer column shape (excluding trailing location columns).
    pub shape: Shape,
    /// Sealed located answer rows.
    pub rows: Box<[LocatedAnswer]>,
}

/// The packed rows a rule reports for a file (`Send + Sync`).
/// Read through `StoredRead`, the last two `Number` columns are the row's line and column.
#[derive(Debug)]
pub struct AnswerRows(AnswerRowsStorage);

impl From<AnswerRowsStorage> for AnswerRows {
    fn from(storage: AnswerRowsStorage) -> Self {
        Self(storage)
    }
}

impl AsRef<AnswerRowsStorage> for AnswerRows {
    fn as_ref(&self) -> &AnswerRowsStorage {
        &self.0
    }
}

/// Internal builder storage for accumulating located answer rows.
#[derive(Debug)]
pub(super) struct AnswerRowsWriterStorage {
    /// Declared answer column shape.
    pub shape: Shape,
    /// Accumulated located answer rows before sealing.
    pub rows: Vec<LocatedAnswer>,
}

/// A writer of a rule's packed answer rows.
#[derive(Debug)]
pub struct AnswerRowsWriter(AnswerRowsWriterStorage);

impl From<AnswerRowsWriterStorage> for AnswerRowsWriter {
    fn from(storage: AnswerRowsWriterStorage) -> Self {
        Self(storage)
    }
}

impl From<AnswerRowsWriter> for AnswerRowsWriterStorage {
    fn from(writer: AnswerRowsWriter) -> Self {
        writer.0
    }
}

impl AsMut<AnswerRowsWriterStorage> for AnswerRowsWriter {
    fn as_mut(&mut self) -> &mut AnswerRowsWriterStorage {
        &mut self.0
    }
}
