//! Unit tests for `AnswerRowsWriter` and `AnswerRows` allocation adoption and location columns.

use super::service::AnswerService;
use crate::tables::concepts::worker_room::{service::RoomService, types::WorkerRoom};
use crate::tables::constants::NULL_WORD;
use crate::tables::types_test::test_shape;
use ryo_table::{
    AnswerLocation, AnswerWrite as _, CellKind, CellWord, ColumnNumber, Count, Half, RowCount,
    RowNumber, StoredRead as _,
};
use std::rc::Rc;

#[test]
fn answer_rows_read_back_the_located_cells_and_places() {
    let shape = test_shape(&[("node", CellKind::Node), ("sym", CellKind::Symbol)]);
    let room = RoomService::new(Rc::new(WorkerRoom::default()), instrumentation::Off);
    let mut answer_writer = AnswerService::new(Rc::new(room)).open(&shape, RowCount::from(3));

    let first_words: Box<[CellWord]> = vec![CellWord::from(11_u64), CellWord::from(22_u64)].into();
    let first_ptr = first_words.as_ptr();
    answer_writer.answer(
        first_words,
        AnswerLocation {
            line: Half::from(14),
            column: Half::from(7),
        },
    );

    let second_words: Box<[CellWord]> = vec![CellWord::from(33_u64), CellWord::from(44_u64)].into();
    let second_ptr = second_words.as_ptr();
    answer_writer.answer(
        second_words,
        AnswerLocation {
            line: Half::from(99),
            column: Half::from(3),
        },
    );

    let unplaced_words: Box<[CellWord]> = vec![CellWord::from(55_u64), NULL_WORD].into();
    answer_writer.answer(
        unplaced_words,
        AnswerLocation {
            line: Half::from(0),
            column: Half::from(0),
        },
    );

    let rows = answer_writer.finish();
    assert_eq!(rows.width(), Count::from(4));
    assert_eq!(rows.rows(), RowCount::from(3));
    assert_eq!(rows.kind(ColumnNumber::from(0)), CellKind::Node);
    assert_eq!(rows.kind(ColumnNumber::from(1)), CellKind::Symbol);
    assert_eq!(rows.kind(ColumnNumber::from(2)), CellKind::Number);
    assert_eq!(rows.kind(ColumnNumber::from(3)), CellKind::Number);

    // Verify zero-copy adoption of caller's Box<[CellWord]> buffers.
    assert_eq!(rows.entries()[0].words.as_ptr(), first_ptr);
    assert_eq!(rows.entries()[1].words.as_ptr(), second_ptr);

    // Row 0: words + nonzero location (14, 7).
    assert_eq!(
        rows.cell(RowNumber::from(0), ColumnNumber::from(0)),
        CellWord::from(11_u64)
    );
    assert_eq!(
        rows.cell(RowNumber::from(0), ColumnNumber::from(1)),
        CellWord::from(22_u64)
    );
    assert_eq!(
        rows.cell(RowNumber::from(0), ColumnNumber::from(2)),
        CellWord::from(14_u64)
    );
    assert_eq!(
        rows.cell(RowNumber::from(0), ColumnNumber::from(3)),
        CellWord::from(7_u64)
    );

    // Row 1: distinct nonzero location (99, 3).
    assert_eq!(
        rows.cell(RowNumber::from(1), ColumnNumber::from(2)),
        CellWord::from(99_u64)
    );
    assert_eq!(
        rows.cell(RowNumber::from(1), ColumnNumber::from(3)),
        CellWord::from(3_u64)
    );

    // Row 2: unplaced location (0, 0) and NULL word preserved.
    assert_eq!(
        rows.cell(RowNumber::from(2), ColumnNumber::from(1)),
        NULL_WORD
    );
    assert_eq!(
        rows.cell(RowNumber::from(2), ColumnNumber::from(2)),
        CellWord::from(0_u64)
    );
    assert_eq!(
        rows.cell(RowNumber::from(2), ColumnNumber::from(3)),
        CellWord::from(0_u64)
    );
}
