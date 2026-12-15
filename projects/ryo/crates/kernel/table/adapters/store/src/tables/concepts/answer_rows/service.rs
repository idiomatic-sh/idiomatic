//! Open an answer stream and record its declared capacity.
use super::interface::AnswerRowsServicePort;
use crate::tables::concepts::answer_writer::interface::AnswerWriterServicePort;
use crate::tables::types::StorePoint;
use instrumentation::Instruments;
use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::RowCount;

/// Worker-local answer stream provider.
pub(super) struct AnswerRowsService<F, I> {
    /// Configured writer for one declaration.
    open: F,
    /// Worker measurements.
    instruments: I,
}
impl<F, I> AnswerRowsService<F, I>
where
    I: Instruments,
{
    /// Bind the stream provider.
    pub(super) fn new(open: F, instruments: I) -> Self {
        Self { open, instruments }
    }
}
impl<F, I, W, R> AnswerRowsServicePort for AnswerRowsService<F, I>
where
    I: Instruments,
    F: Fn(Shape, RowCount) -> W,
    W: AnswerWriterServicePort<Table = R>,
    R: StoredReadServicePort + Send + Sync + 'static,
{
    type Answers = R;
    type Writer = W;
    fn open(&self, shape: &Shape, room: RowCount) -> Self::Writer {
        let count = |name: crate::tables::types::StoreCount| instrumentation::MeasurementCount {
            name: name.into(),
            value: u64::try_from(usize::from(room)).unwrap_or(u64::MAX).into(),
        };
        self.instruments.measure_with_counts(
            StorePoint::TablesAnswers.into(),
            &[
                count(crate::tables::types::StoreCount::RowsIn),
                count(crate::tables::types::StoreCount::RowsOut),
            ],
            || (self.open)(shape.clone(), room),
        )
    }
}
