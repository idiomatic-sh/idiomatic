//! A reader loan retains its first table even if a second bind fails.
use super::interface::InputStoreServicePort as _;
use crate::operator_catalog::errors::OperatorFault;
use crate::test_dispatch;
use crate::test_tables::{Store, TestTable};
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use std::cell::OnceCell;

#[test]
fn duplicate_loan_keeps_the_first_table_readable() {
    let store = Store::<false>::default();
    let slot = OnceCell::new();
    let shape = test_dispatch::numeric_shape(1);
    let reader = store
        .read_held(&slot, TestTable::from_rows(&shape, &[&[19]]))
        .unwrap();
    assert!(matches!(
        store.read_held(&slot, TestTable::from_rows(&shape, &[])),
        Err(OperatorFault::WrongBinding)
    ));
    assert_eq!(usize::from(reader.rows()), 1);
    assert_eq!(slot.get().unwrap().rows_as_words(), [[19]]);
}
