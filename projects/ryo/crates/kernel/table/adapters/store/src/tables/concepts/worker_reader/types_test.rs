//! Unit tests for `WorkerReader` and `WorkerPieces` type wrappers.

use super::types::{PiecesCursor, ReaderSource, WorkerPieces, WorkerReader};
use crate::column_pool::service::ColumnPoolService;
use instrumentation::Off;

#[test]
fn empty_reader_and_single_pieces_preserve_cursor_state() {
    let reader: WorkerReader<'_, ColumnPoolService<Off>, Off> =
        WorkerReader::from_source(ReaderSource::Empty);
    assert!(matches!(reader.source(), ReaderSource::Empty));
    let mut pieces = WorkerPieces::from_cursor(PiecesCursor::Single(Some(reader)));
    assert!(matches!(pieces.cursor_mut(), PiecesCursor::Single(Some(_))));
}
