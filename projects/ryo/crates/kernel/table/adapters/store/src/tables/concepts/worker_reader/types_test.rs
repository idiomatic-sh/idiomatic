//! Unit tests for `WorkerReader` and `WorkerPieces` type wrappers.

use super::types::{PiecesCursor, ReaderSource, WorkerPieces, WorkerReader};
use crate::column_pool::service::ColumnPoolService;
use instrumentation::Off;

#[test]
fn empty_reader_and_single_pieces_preserve_cursor_state() {
    let reader: WorkerReader<'_, WorkerContext<ColumnPoolService<Off>, Off>> =
        WorkerReader::from_source(ReaderSource::Empty);
    assert!(matches!(reader.0, ReaderSource::Empty));
    let pieces: WorkerPieces<'_, WorkerContext<ColumnPoolService<Off>, Off>> =
        WorkerPieces::from_cursor(PiecesCursor::Single(Some(reader)));
    assert!(matches!(pieces.0, PiecesCursor::Single(Some(_))));
}

/// Pool, room, column, and population services bound to a test worker.
type WorkerContext<P, I> = crate::tables::concepts::worker_table::service::TableService<
    P,
    I,
    crate::tables::concepts::worker_room::service::RoomService<I>,
    crate::tables::concepts::kept_indexes::service::IndexService<I>,
    crate::tables::concepts::worker_column::service::ColumnService<I>,
    crate::tables::concepts::population::service::PopulationService<
        I,
        crate::tables::concepts::worker_room::service::RoomService<I>,
        crate::tables::concepts::kept_indexes::service::IndexService<I>,
    >,
>;
