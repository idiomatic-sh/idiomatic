//! Open a reader on published answer rows.
use super::super::answer_rows::types::LocatedAnswer;
use super::interface::AnswerReaderServicePort;
use super::service::AnswerReaderService;
use instrumentation::Instruments;
use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::table::schema::Shape;

/// Bind an immutable block for cross-worker reads.
pub(crate) fn new<I>(
    shape: Shape,
    rows: Box<[LocatedAnswer]>,
    kit: &I,
) -> impl AnswerReaderServicePort + StoredReadServicePort + Send + Sync + 'static + use<I>
where
    I: Instruments,
{
    AnswerReaderService::new(shape, rows, kit)
}
