//! Behavioral proof of `AnswerRows` and `AnswerRowsWriter` construction.

use super::super::answer_reader::interface::AnswerReaderServicePort;
use super::interface::AnswerWriterServicePort;
use crate::tables::types_test::test_shape;
use ryo_table::answer_write::interface::AnswerWriteServicePort;
use ryo_table::table::types::AnswerLocation;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::Half;
use ryo_table::table::types::RowCount;

#[test]
fn answer_rows_writer_retains_entries_and_shape() {
    let decl = test_shape(&[("id", CellKind::Number)]);
    check(super::factory::new(
        decl,
        RowCount::from(1),
        |shape, rows| super::super::answer_reader::factory::new(shape, rows, &instrumentation::Off),
        &instrumentation::Off,
    ));
}
fn check(
    mut writer: impl AnswerWriterServicePort + AnswerWriteServicePort<Table: AnswerReaderServicePort>,
) {
    let decl = test_shape(&[("id", CellKind::Number)]);
    let words: Box<[CellWord]> = Box::from([CellWord::from(9_u64)]);
    let ptr = words.as_ptr();
    let one = 1_usize;
    assert_eq!(writer.pending().len(), 0);
    assert_ne!(writer.pending().len(), one);
    writer.answer(
        words,
        AnswerLocation {
            line: Half::from(3_u32),
            column: Half::from(4_u32),
        },
    );
    assert_eq!(writer.pending().len(), one);
    assert_eq!(writer.pending()[0].words.as_ref(), &[CellWord::from(9_u64)]);
    assert_eq!(writer.pending()[0].location.line, Half::from(3_u32));
    assert_eq!(writer.pending()[0].location.column, Half::from(4_u32));
    let built = writer.finish();
    assert_eq!(built.shape(), &decl);
    assert_eq!(built.entries().len(), 1);
    assert_eq!(built.entries()[0].location.line, Half::from(3_u32));
    assert_eq!(built.entries()[0].location.column, Half::from(4_u32));
    assert_eq!(built.entries()[0].words.as_ptr(), ptr);
}
