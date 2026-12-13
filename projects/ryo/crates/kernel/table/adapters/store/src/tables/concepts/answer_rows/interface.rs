//! Open a measured answer writer.

use super::types::AnswerRowsWriter;
use ryo_table::{RowCount, Shape};

/// Open a measured answer writer.
pub(crate) trait Answers {
    /// Open the worker’s answer writer with space for located rows.
    fn open(&self, shape: &Shape, room: RowCount) -> AnswerRowsWriter;
}
