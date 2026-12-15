//! Check the schema and the two trailing columns independently.
use super::super::answer_rows::types::LocatedAnswer;
use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::table::types::{AnswerLocation, CellKind, CellWord, Count, Half, RowCount};

#[test]
fn reads_located_answers() {
    let shape = crate::tables::types_test::test_shape(&[("key", CellKind::Symbol)]);
    let entry = LocatedAnswer {
        words: Box::new([7_u64.into()]),
        location: AnswerLocation {
            line: 11.into(),
            column: 13.into(),
        },
    };
    check(&super::factory::new(
        shape,
        Box::new([entry]),
        &instrumentation::Off,
    ));
}
fn check(service: &(impl super::interface::AnswerReaderServicePort + StoredReadServicePort)) {
    assert_eq!(
        service.shape(),
        &crate::tables::types_test::test_shape(&[("key", CellKind::Symbol)])
    );
    assert_eq!(service.entries().len(), 1);
    assert_eq!(
        service.entries()[0].words.as_ref(),
        &[CellWord::from(7_u64)]
    );
    assert_eq!(service.entries()[0].location.line, Half::from(11_u32));
    assert_eq!(service.entries()[0].location.column, Half::from(13_u32));
    assert_eq!(service.rows(), RowCount::from(1));
    assert_eq!(service.width(), Count::from(3));
    assert_eq!(service.kind(0.into()), CellKind::Symbol);
    assert_eq!(service.kind(1.into()), CellKind::Number);
    assert_eq!(service.cell(0.into(), 0.into()), CellWord::from(7_u64));
    assert_eq!(service.cell(0.into(), 1.into()), CellWord::from(11_u64));
    assert_eq!(service.cell(0.into(), 2.into()), CellWord::from(13_u64));
}
