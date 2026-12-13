//! Unit tests for `WorkerReader` and `WorkerPieces` type wrappers.

use super::types::{PiecesCursor, ReaderSource, WorkerPieces, WorkerReader};
use crate::column_pool::service::ColumnPoolService;
use instrumentation::Off;

#[test]
fn empty_reader_and_single_pieces_preserve_cursor_state() {
    type Factory = crate::Stores<
        ColumnPoolService<Off>,
        Off,
        crate::tables::types_test::worker_builder::TableWorker<Off>,
    >;
    type Store = <Factory as ryo_table::StoreFactory>::Store;
    let reader: <Store as ryo_table::Tables>::Reader<'_> =
        WorkerReader::from_source(ReaderSource::Empty);
    assert!(matches!(reader.0, ReaderSource::Empty));
    let pieces = WorkerPieces::from_cursor(PiecesCursor::Single(Some(reader)));
    assert!(matches!(pieces.0, PiecesCursor::Single(Some(_))));
}
