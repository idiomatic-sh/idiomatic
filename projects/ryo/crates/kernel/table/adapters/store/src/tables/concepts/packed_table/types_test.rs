//! Behavioral proof of `PackedTable` handle accessors.

use super::types::{HomeFile, PackedTable};
use crate::tables::concepts::packed_words::types::{StoredWords, Words};
use crate::tables::types_test::test_shape;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::RowCount;
use std::sync::Arc;

#[test]
fn packed_table_preserves_shape_rows_home_and_columns() {
    let decl = test_shape(&[("x", CellKind::Number)]);
    let cols: Arc<[Arc<StoredWords>]> = Arc::from([Arc::new(StoredWords::standalone(
        Words::Constant(CellWord::from(5_u64)),
    ))]);
    let packed = PackedTable::from_parts(
        decl.clone(),
        RowCount::from(3),
        HomeFile(7),
        Arc::clone(&cols),
    );
    assert_eq!(packed.shape(), &decl);
    assert_eq!(packed.row_count(), RowCount::from(3));
    assert_eq!(packed.home(), HomeFile(7));
    assert!(Arc::ptr_eq(packed.columns(), &cols));
}
