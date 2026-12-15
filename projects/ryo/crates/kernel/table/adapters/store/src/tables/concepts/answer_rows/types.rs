//! Packed answer rows reported for one rule in one file.

use ryo_table::table::types::AnswerLocation;
use ryo_table::table::types::CellWord;

/// One kept answer row with its typed cells and separate source location.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LocatedAnswer {
    /// Typed cell words adopted directly from the caller.
    pub words: Box<[CellWord]>,
    /// Line and column location reported beside the row.
    pub location: AnswerLocation,
}
