//! Unit tests for `WorkerReader` and `WorkerPieces` type wrappers.
use super::service::WorkerReader;
use super::types::{PiecesCursor, ReaderSource, WorkerPieces};
use crate::tables::concepts::worker_table::interface::WorkerTableServicePort;
use instrumentation::Off;
use std::marker::PhantomData;
use std::rc::Rc;

#[test]
fn empty_reader_and_single_pieces_preserve_cursor_state() {
    fn check<C>(_: &C)
    where
        C: WorkerTableServicePort,
    {
        let reader: WorkerReader<'_, C> = WorkerReader(ReaderSource::Empty);
        assert!(matches!(reader.0, ReaderSource::Empty));
        let pieces: WorkerPieces<'_, C, WorkerReader<'_, C>> =
            WorkerPieces(PiecesCursor::Single(Some(reader.0)), PhantomData);
        assert!(matches!(pieces.0, PiecesCursor::Single(Some(_))));
    }
    let context = crate::tables::types_test::context(
        crate::tables::types_test::pool::new(Off),
        Rc::default(),
    );
    check(context.as_ref());
}
