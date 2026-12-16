//! Cloning a literal table shares the authored column and cell order.
use super::types::{RowsArguments, SharedRows};
use crate::operands::types::ConstantRow;
use std::ptr;

#[test]
fn shared_rows_retain_one_copy_of_the_authored_table() {
    let table = RowsArguments {
        columns: vec!["path".to_owned().into(), "name".to_owned().into()],
        rows: vec![ConstantRow {
            cells: vec!["src/main.rs".to_owned().into(), "main".to_owned().into()],
        }],
    };
    let shared = SharedRows::from(table.clone());
    let second = shared.clone();
    assert!(ptr::eq(shared.as_ref(), second.as_ref()));
    drop(shared);
    assert_eq!(second.as_ref(), &table);
}
