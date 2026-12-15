//! Inspect the packed answers and their schema.
use super::super::answer_rows::types::LocatedAnswer;
use ryo_table::table::schema::Shape;

/// Borrow published answers without translating or copying cells.
pub(crate) trait AnswerReaderServicePort {
    /// Schema excluding source location columns.
    fn shape(&self) -> &Shape;
    /// Located entries in original order.
    fn entries(&self) -> &[LocatedAnswer];
}
