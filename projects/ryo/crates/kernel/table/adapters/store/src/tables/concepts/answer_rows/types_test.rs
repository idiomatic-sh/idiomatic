//! Behavioral proof of `AnswerRows` and `AnswerRowsWriter` construction.

use super::types::AnswerRowsWriter;
use crate::tables::types_test::test_shape;
use ryo_table::answer_write::interface::AnswerWriteServicePort as _;
use ryo_table::table::types::AnswerLocation;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::Half;
use ryo_table::table::types::RowCount;

#[test]
fn answer_rows_writer_retains_entries_and_shape() {
    let decl = test_shape(&[("id", CellKind::Number)]);
    let mut writer = AnswerRowsWriter::with_room(decl.clone(), RowCount::from(1));
    let words: Box<[CellWord]> = Box::from([CellWord::from(9_u64)]);
    let ptr = words.as_ptr();
    writer.answer(
        words,
        AnswerLocation {
            line: Half::from(3_u32),
            column: Half::from(4_u32),
        },
    );
    let built = writer.finish();
    assert_eq!(&built.shape, &decl);
    assert_eq!(built.rows.len(), 1);
    assert_eq!(built.rows[0].words.as_ptr(), ptr);
}
