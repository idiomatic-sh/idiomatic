//! Packed answer rows reported for one rule in one file.

use ryo_table::{AnswerLocation, CellWord, RowCount, Shape};

/// One kept answer row with its typed cells and separate source location.
#[derive(Clone, Debug)]
pub(crate) struct LocatedAnswer {
    /// Typed cell words adopted directly from the caller.
    pub words: Box<[CellWord]>,
    /// Line and column location reported beside the row.
    pub location: AnswerLocation,
}

/// The packed rows a rule reports for a file (`Send + Sync`).
/// Read through `StoredRead`, the last two `Number` columns are the row's line and column.
#[derive(Debug)]
pub struct AnswerRows {
    /// Declared answer column shape (excluding trailing location columns).
    shape: Shape,
    /// Sealed located answer rows.
    rows: Box<[LocatedAnswer]>,
}

impl AnswerRows {
    /// Wraps finished answer rows with their declared shape.
    pub(crate) const fn from_parts(shape: Shape, rows: Box<[LocatedAnswer]>) -> Self {
        Self { shape, rows }
    }

    /// Borrows the declared shape of these answer rows.
    pub(crate) const fn shape(&self) -> &Shape {
        &self.shape
    }

    /// Borrows the kept located answer rows.
    pub(crate) const fn entries(&self) -> &[LocatedAnswer] {
        &self.rows
    }
}

/// A writer of a rule's packed answer rows.
#[derive(Debug)]
pub struct AnswerRowsWriter {
    /// Declared answer column shape.
    shape: Shape,
    /// Accumulated located answer rows before sealing.
    rows: Vec<LocatedAnswer>,
}

impl AnswerRowsWriter {
    /// Opens a writer with capacity for `room` answer rows.
    pub(crate) fn with_room(shape: Shape, room: RowCount) -> Self {
        Self {
            shape,
            rows: Vec::with_capacity(usize::from(room)),
        }
    }

    /// Appends one located answer row.
    pub(crate) fn push(&mut self, entry: LocatedAnswer) {
        self.rows.push(entry);
    }

    /// Seals accumulated rows into sendable `AnswerRows`.
    pub(crate) fn into_rows(self) -> AnswerRows {
        AnswerRows::from_parts(self.shape, self.rows.into_boxed_slice())
    }
}
