//! Probe ordering and null handling must agree with the caller's join policy.
use super::interface::WriterStoreServicePort as _;
use crate::kernels::concepts::keyed::schema::NullKeyPolicy;
use crate::run::types::FileBuffers;
use crate::test_dispatch;
use crate::test_tables::{Store, TestTable};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;

#[test]
fn ordered_gather_restores_source_order_and_applies_the_null_policy() {
    let FileBuffers {
        mut store,
        mut scratch,
    } = FileBuffers::from(Store::<true>::default());
    let shape = test_dispatch::numeric_shape(1);
    let source = TestTable::from_rows(&shape, &[&[4], &[u64::MAX], &[2], &[4], &[3]]);
    let probe = TestTable::from_rows(&shape, &[&[u64::MAX], &[2], &[4]]);
    let column = 0.into();
    let reader = store.read(&source);
    let keys = store.each_key(&probe, column);
    let grouped = store
        .gather_keys(&mut scratch, &shape, &reader, column, keys)
        .unwrap();
    assert_eq!(grouped.rows_as_words(), [[2], [4], [4], [u64::MAX]]);
    let ordered_keys = store.each_key(&probe, column);
    let kept = store
        .gather_keys_ordered(
            &mut scratch,
            &shape,
            &reader,
            column,
            ordered_keys,
            NullKeyPolicy::KeepNull,
        )
        .unwrap();
    assert_eq!(kept.rows_as_words(), [[4], [u64::MAX], [2], [4]]);
    let skip_null_probe = store.each_key(&probe, column);
    let skipped = store
        .gather_keys_ordered(
            &mut scratch,
            &shape,
            &reader,
            column,
            skip_null_probe,
            NullKeyPolicy::SkipNull,
        )
        .unwrap();
    assert_eq!(skipped.rows_as_words(), [[4], [2], [4]]);
}
