//! Select a writer when opening the answer stream provider.
use super::interface::AnswerRowsServicePort;
use super::service::AnswerRowsService;
use crate::tables::concepts::answer_writer::interface::AnswerWriterServicePort;
use instrumentation::Instruments;
use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::RowCount;

/// Bind the provider before opening the worker.
pub(crate) fn new<F, I, W, R>(open: F, instruments: I) -> impl AnswerRowsServicePort
where
    I: Instruments,
    F: Fn(Shape, RowCount) -> W,
    W: AnswerWriterServicePort<Table = R>,
    R: StoredReadServicePort + Send + Sync + 'static,
{
    AnswerRowsService::new(open, instruments)
}
