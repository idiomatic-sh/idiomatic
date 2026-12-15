//! Access the pending batch of located answers.
use super::super::answer_rows::types::LocatedAnswer;
use ryo_table::answer_write::interface::AnswerWriteServicePort;

/// A writer owns its rows until the caller publishes them.
pub(crate) trait AnswerWriterServicePort: AnswerWriteServicePort {
    /// Entries in insertion order, including their original word allocations.
    fn pending(&mut self) -> &mut Vec<LocatedAnswer>;
}
