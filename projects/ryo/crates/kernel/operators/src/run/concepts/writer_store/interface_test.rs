//! Probe ordering and null handling must agree with the caller's join policy.
use super::interface::{WriterSessionServicePort as _, WriterStoreServicePort};
use crate::operands::types::NullKeyPolicy;
use crate::run::types::{FileBuffers, NodeTable, TableHandle};
use crate::test_dispatch;
use crate::test_tables::{Store, TestTable};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;

#[test]
fn publication_recycles_only_opened_empty_outputs() {
    let mut store = Store::<true>::default();
    let shape = test_dispatch::numeric_shape(1);
    assert!(matches!(store.publish_output(None), NodeTable::Empty));
    assert_eq!(store.pooled_tables(), 0);

    let empty = TestTable::from_rows(&shape, &[]);
    assert!(matches!(
        store.publish_output(Some(empty)),
        NodeTable::Empty
    ));
    assert_eq!(store.pooled_tables(), 1);

    let empty_address = store.pooled_addresses().next().unwrap();
    let rows = TestTable::from_rows(&shape, &[&[23], &[41]]);
    let NodeTable::Materialized(TableHandle::Owned(output)) = store.publish_output(Some(rows))
    else {
        panic!("a populated output must remain available");
    };
    assert_eq!(output.rows_as_words(), [[23], [41]]);
    assert_eq!(
        store.pooled_addresses().collect::<Vec<_>>(),
        [empty_address]
    );
}

#[test]
fn ordered_gather_restores_source_order_and_applies_the_null_policy() {
    let FileBuffers {
        mut store,
        mut scratch,
        ..
    } = FileBuffers::from(Store::<true>::default());
    let shape = test_dispatch::numeric_shape(1);
    let source = TestTable::from_rows(&shape, &[&[4], &[u64::MAX], &[2], &[4], &[3]]);
    let probe = TestTable::from_rows(&shape, &[&[u64::MAX], &[2], &[4]]);
    let column = 0.into();
    let reader = store.read(&source);
    let keys = store.each_key(&probe, column);
    let grouped =
        <Store<true> as WriterStoreServicePort>::Session::from((&mut store, &mut scratch))
            .gather_keys(&shape, &reader, column, keys)
            .unwrap();
    assert_eq!(grouped.rows_as_words(), [[2], [4], [4], [u64::MAX]]);
    let ordered_keys = store.each_key(&probe, column);
    let kept = <Store<true> as WriterStoreServicePort>::Session::from((&mut store, &mut scratch))
        .gather_keys_ordered(
            &shape,
            &reader,
            column,
            ordered_keys,
            NullKeyPolicy::KeepNull,
        )
        .unwrap();
    assert_eq!(kept.rows_as_words(), [[4], [u64::MAX], [2], [4]]);
    let skip_null_probe = store.each_key(&probe, column);
    let skipped =
        <Store<true> as WriterStoreServicePort>::Session::from((&mut store, &mut scratch))
            .gather_keys_ordered(
                &shape,
                &reader,
                column,
                skip_null_probe,
                NullKeyPolicy::SkipNull,
            )
            .unwrap();
    assert_eq!(skipped.rows_as_words(), [[4], [2], [4]]);
}
