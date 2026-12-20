//! Behavioral proof of `AnswerRows` and `AnswerRowsWriter` construction.
use super::super::answer_reader::interface::AnswerReaderServicePort as _;
use super::super::answer_rows::types::LocatedAnswer;
use super::interface::AnswerWriterServicePort;
use crate::tables::types_test;
use instrumentation::Off;
use ryo_table::answer_write::interface::AnswerWriteServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::types::{AnswerLocation, CellKind, CellWord, Half, RowCount};

#[test]
fn answer_writer_publishes_the_submitted_rows() {
    let decl = types_test::test_shape(&[("id", CellKind::Number)]);
    check(super::factory::new(
        decl,
        RowCount::from(1),
        |shape, rows| super::super::answer_reader::factory::new(shape, rows, &Off),
        &Off,
    ));
}
fn check<T>(mut writer: impl AnswerWriterServicePort<Table = T>)
where
    T: super::super::answer_reader::interface::AnswerReaderServicePort,
{
    let words: Box<[CellWord]> = Box::from([CellWord::from(9_u64)]);
    let ptr = words.as_ptr();
    let entries = [LocatedAnswer {
        words: Box::from([CellWord::from(9_u64)]),
        location: AnswerLocation {
            line: Half::from(3_u32),
            column: Half::from(4_u32),
        },
    }];
    let location = AnswerLocation {
        line: Half::from(3_u32),
        column: Half::from(4_u32),
    };
    let expected = entries.as_slice();
    let empty: &[LocatedAnswer] = &[];
    assert_eq!(writer.pending(), empty);
    assert_ne!(writer.pending(), expected);
    writer.answer(words, location);
    assert_eq!(writer.pending(), expected);
    assert_eq!(writer.pending()[0].words.as_ptr(), ptr);
    let published = writer.finish();
    assert_eq!(
        published.shape(),
        &types_test::test_shape(&[("id", CellKind::Number)])
    );
    assert_eq!(published.entries(), entries.as_slice());
}

#[test]
fn publication_preserves_the_original_allocation_and_schema() {
    let shape = types_test::test_shape(&[("key", CellKind::Symbol), ("count", CellKind::Number)]);
    let mut writer = super::factory::new(
        shape.clone(),
        RowCount::from(1),
        |decl, rows| super::super::answer_reader::factory::new(decl, rows, &Off),
        &Off,
    );
    let words: Box<[CellWord]> = Box::from([CellWord::from(9_u64), CellWord::from(27_u64)]);
    let pointer = words.as_ptr();
    writer.answer(
        words,
        AnswerLocation {
            line: 3.into(),
            column: 4.into(),
        },
    );
    let built = writer.finish();
    assert_eq!(built.shape(), &shape);
    assert_eq!(built.entries()[0].words.as_ptr(), pointer);
    assert_eq!(built.rows(), RowCount::from(1));
    for (column, word) in (0_u32..).zip([9_u64, 27, 3, 4]) {
        assert_eq!(built.cell(0.into(), column.into()), CellWord::from(word));
    }
}
