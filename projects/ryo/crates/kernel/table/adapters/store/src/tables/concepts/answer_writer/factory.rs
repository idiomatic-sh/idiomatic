//! Bind the publisher when opening the answer writer.
use super::super::answer_rows::types::LocatedAnswer;
use super::interface::AnswerWriterServicePort;
use super::service::AnswerWriterService;
use instrumentation::Instruments;
use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::RowCount;

/// Reserve one batch with its selected publisher. The writer only hands off owned
/// data. The answer stream provider requires a readable result when binding it.
pub fn new<F, R, I>(
    shape: Shape,
    room: RowCount,
    publish: F,
    kit: &I,
) -> impl AnswerWriterServicePort<Table = R> + use<F, R, I>
where
    I: Instruments,
    F: FnOnce(Shape, Box<[LocatedAnswer]>) -> R,
    R: StoredReadServicePort + Send + Sync + 'static,
{
    AnswerWriterService::new(shape, room, publish, kit)
}
