//! Bind the publisher when opening the answer writer.
use super::super::answer_rows::types::LocatedAnswer;
use super::interface::AnswerWriterServicePort;
use instrumentation::Instruments;
use ryo_table::answer_write::interface::AnswerWriteServicePort;
use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::RowCount;

/// Reserve one batch with its selected publisher.
pub(crate) fn new<F, R, I>(
    shape: Shape,
    room: RowCount,
    publish: F,
    kit: &I,
) -> impl AnswerWriterServicePort + AnswerWriteServicePort<Table = R> + use<F, R, I>
where
    I: Instruments,
    F: FnOnce(Shape, Box<[LocatedAnswer]>) -> R,
    R: StoredReadServicePort + Send + Sync + 'static,
{
    super::service::AnswerWriterService::new(shape, room, publish, kit)
}
