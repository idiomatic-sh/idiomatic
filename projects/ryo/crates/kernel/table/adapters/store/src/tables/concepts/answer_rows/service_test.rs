//! Unit tests for `AnswerRowsWriter` and `AnswerRows` allocation adoption and location columns.

use crate::tables::concepts::answer_writer::interface::AnswerWriterServicePort as _;
use crate::tables::constants::NULL_WORD;
use crate::tables::types_test::test_shape;
use ryo_table::answer_write::interface::AnswerWriteServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::AnswerLocation;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::Count;
use ryo_table::table::types::Half;
use ryo_table::table::types::RowCount;
use ryo_table::table::types::RowNumber;

#[test]
fn answer_rows_read_back_the_located_cells_and_places() {
    check(&super::factory::new(
        |shape, room| {
            super::super::answer_writer::factory::new(
                shape,
                room,
                |decl, rows| {
                    super::super::answer_reader::factory::new(decl, rows, &instrumentation::Off)
                },
                &instrumentation::Off,
            )
        },
        instrumentation::Off,
    ));
}
fn check(service: &impl super::interface::AnswerRowsServicePort) {
    let shape = test_shape(&[("node", CellKind::Node), ("sym", CellKind::Symbol)]);

    assert_eq!(
        service.open(&shape, 0.into()).finish().width(),
        Count::from(4)
    );
    assert_eq!(
        service.open(&shape, 3.into()).finish().rows(),
        RowCount::from(0)
    );
    let mut answer_writer = service.open(&shape, RowCount::from(3));

    assert!(answer_writer.pending().capacity() >= 3);
    let reservation = answer_writer.pending().as_ptr();
    let first_words: Box<[CellWord]> = vec![CellWord::from(11_u64), CellWord::from(22_u64)].into();

    answer_writer.answer(
        first_words,
        AnswerLocation {
            line: Half::from(14),
            column: Half::from(7),
        },
    );

    let second_words: Box<[CellWord]> = vec![CellWord::from(33_u64), CellWord::from(44_u64)].into();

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

    assert_eq!(answer_writer.pending().as_ptr(), reservation);
    // Opening another batch must leave these pending rows intact.
    let empty: &[super::types::LocatedAnswer] = &[];
    assert_eq!(service.open(&shape, 3.into()).pending(), empty);
    let rows = answer_writer.finish();
    assert_eq!(rows.width(), Count::from(4));
    assert_eq!(rows.rows(), RowCount::from(3));
    assert_eq!(rows.kind(ColumnNumber::from(0)), CellKind::Node);
    assert_eq!(rows.kind(ColumnNumber::from(1)), CellKind::Symbol);
    assert_eq!(rows.kind(ColumnNumber::from(2)), CellKind::Number);
    assert_eq!(rows.kind(ColumnNumber::from(3)), CellKind::Number);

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

    // Verify a second row with a different value in each cell.
    assert_eq!(rows.cell(1.into(), 0.into()), CellWord::from(33_u64));
    assert_eq!(rows.cell(1.into(), 1.into()), CellWord::from(44_u64));
    assert_eq!(
        rows.cell(RowNumber::from(1), ColumnNumber::from(2)),
        CellWord::from(99_u64)
    );
    assert_eq!(
        rows.cell(RowNumber::from(1), ColumnNumber::from(3)),
        CellWord::from(3_u64)
    );

    // Unplaced values keep their null word and zero location.
    assert_eq!(rows.cell(2.into(), 0.into()), CellWord::from(55_u64));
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
