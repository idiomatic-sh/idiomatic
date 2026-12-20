//! Adopt answer buffers and seal the batch in arrival order.
use super::super::answer_rows::types::{LocatedAnswer, LocatedAnswers};
use super::interface::AnswerWriterServicePort;
use crate::tables::types::StorePoint;
use instrumentation::Instruments;
use ryo_table::answer_write::interface::AnswerWriteServicePort;
use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{AnswerLocation, CellWord, RowCount};

/// Pending batch and its selected publisher.
pub(super) struct AnswerWriterService<F> {
    /// Declared columns.
    shape: Shape,
    /// Accumulated rows before sealing.
    rows: LocatedAnswers,
    /// Called exactly once on publication.
    publish: F,
}
impl<F> AnswerWriterService<F> {
    /// Reserve the requested row capacity.
    pub(super) fn new(shape: Shape, room: RowCount, publish: F, kit: &impl Instruments) -> Self {
        kit.measure_leaf(StorePoint::AnswerWriterOpen.into(), || Self {
            shape,
            rows: LocatedAnswers(Vec::with_capacity(usize::from(room))),
            publish,
        })
    }
}
impl<F, R> AnswerWriterServicePort for AnswerWriterService<F>
where
    F: FnOnce(Shape, Box<[LocatedAnswer]>) -> R,
    R: StoredReadServicePort,
{
    fn pending(&mut self) -> &mut LocatedAnswers {
        &mut self.rows
    }
}
impl<F, R> AnswerWriteServicePort for AnswerWriterService<F>
where
    F: FnOnce(Shape, Box<[LocatedAnswer]>) -> R,
    R: StoredReadServicePort,
{
    type Table = R;
    fn answer(&mut self, words: Box<[CellWord]>, location: AnswerLocation) {
        self.pending().0.push(LocatedAnswer { words, location });
    }
    fn finish(self) -> R {
        (self.publish)(self.shape, self.rows.0.into_boxed_slice())
    }
}
