//! Packed answer rows reported for one rule in one file.

use ryo_table::table::types::AnswerLocation;
use ryo_table::table::types::CellWord;

/// One kept answer row with its typed cells and separate source location.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocatedAnswer {
    /// Typed cell words adopted directly from the caller.
    pub words: Box<[CellWord]>,
    /// Line and column location reported beside the row.
    pub location: AnswerLocation,
}

/// Ordered buffer of located answers accumulated before sealing.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocatedAnswers(pub Vec<LocatedAnswer>);
