//! Probe ordering and null handling must agree with the caller's join policy.
use super::interface::WriterStoreServicePort as _;
use crate::operands::types::NullKeyPolicy;
use crate::run::concepts::worker_output::types::WrittenTable;
use crate::run::concepts::writers::{
    factory, interface::WriterGatherServicePort as _, service_test,
};
use crate::run::types::{FileBuffers, NodeTable, TableHandle};
use crate::test_dispatch;
use crate::test_tables::{Store, TestTable};
use instrumentation::Off;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;

#[test]
fn publication_recycles_only_opened_empty_outputs() {
    let mut store = Store::<true>::default();
    let shape = test_dispatch::numeric_shape(1);
    assert!(matches!(
        store.publish_output(WrittenTable::Empty),
        NodeTable::Empty
    ));
    assert_eq!(store.pooled_tables(), 0);

    let empty = TestTable::from_rows(&shape, &[]);
    assert!(matches!(
        store.publish_output(WrittenTable::Materialized(empty)),
        NodeTable::Empty
    ));
    assert_eq!(store.pooled_tables(), 1);

    let empty_address = store.pooled_addresses().next().unwrap();
    let rows = TestTable::from_rows(&shape, &[&[23], &[41]]);
    let NodeTable::Materialized(TableHandle::Owned(output)) =
        store.publish_output(WrittenTable::Materialized(rows))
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
    let mut buffers = FileBuffers::from(Store::<true>::default());
    let writers = factory::new(Off);
    let shape = test_dispatch::numeric_shape(1);
    let source = TestTable::from_rows(&shape, &[&[4], &[u64::MAX], &[2], &[4], &[3]]);
    let probe = TestTable::from_rows(&shape, &[&[u64::MAX], &[2], &[4]]);
    let column = 0.into();
    let reader = buffers.store.read(&source);
    let keys = buffers.store.each_key(&probe, column);
    let grouped = service_test::gather(&writers, &mut buffers, &reader)
        .gather_keys(&shape, column, keys)
        .unwrap();
    assert_eq!(grouped.rows_as_words(), [[2], [4], [4], [u64::MAX]]);
    let ordered_keys = buffers.store.each_key(&probe, column);
    let kept = service_test::gather(&writers, &mut buffers, &reader)
        .gather_keys_ordered(&shape, column, ordered_keys, NullKeyPolicy::KeepNull)
        .unwrap();
    assert_eq!(kept.rows_as_words(), [[4], [u64::MAX], [2], [4]]);
    let skip_null_probe = buffers.store.each_key(&probe, column);
    let skipped = service_test::gather(&writers, &mut buffers, &reader)
        .gather_keys_ordered(&shape, column, skip_null_probe, NullKeyPolicy::SkipNull)
        .unwrap();
    assert_eq!(skipped.rows_as_words(), [[4], [2], [4]]);
}
