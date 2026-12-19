//! Check a known packed column through the read port.
use super::interface::PackedReaderServicePort;
use crate::tables::concepts::packed_table::types::{HomeFile, PackedTable};
use crate::tables::concepts::packed_words::types::{StoredWords, Words};
use instrumentation::Off;
use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::table::types::{CellKind, CellWord, Count, RowCount};
use std::sync::Arc;

#[test]
fn reads_encoded_rows() {
    let shape = crate::tables::types_test::test_shape(&[("id", CellKind::Node)]);
    let words = StoredWords::standalone(Words::Sequence(CellWord::from(10_u64)));
    let block = PackedTable::from_parts(shape, 2.into(), HomeFile(2), Arc::from([Arc::new(words)]));
    check(&super::factory::new(&block, &Off));
}
fn check(reader: &(impl StoredReadServicePort + PackedReaderServicePort)) {
    assert_eq!(reader.block().rows, RowCount::from(2));
    assert_eq!(reader.width(), Count::from(1));
    assert_eq!(reader.rows(), RowCount::from(2));
    assert_eq!(reader.kind(0.into()), CellKind::Node);
    assert_eq!(reader.cell(1.into(), 0.into()), CellWord::from(11_u64));
    assert_eq!(
        reader.cell(2.into(), 0.into()),
        crate::tables::constants::NULL_WORD
    );
}
