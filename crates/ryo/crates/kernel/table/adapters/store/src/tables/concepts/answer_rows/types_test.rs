//! Behavioral proof of `AnswerRows` and `AnswerRowsWriter` construction.

use super::types::{AnswerRowsWriter, LocatedAnswer};
use crate::tables::types_test::test_shape;
use ryo_table::{AnswerLocation, CellKind, CellWord, Half, RowCount};

#[test]
fn answer_rows_writer_retains_entries_and_shape() {
    let decl = test_shape(&[("id", CellKind::Number)]);
    let mut writer = AnswerRowsWriter::with_room(decl.clone(), RowCount::from(1));
    writer.push(LocatedAnswer {
        words: Box::from([CellWord::from(9_u64)]),
        location: AnswerLocation {
            line: Half::from(3_u32),
            column: Half::from(4_u32),
        },
    });
    let built = writer.into_rows();
    assert_eq!(built.shape(), &decl);
    assert_eq!(built.entries().len(), 1);
}
