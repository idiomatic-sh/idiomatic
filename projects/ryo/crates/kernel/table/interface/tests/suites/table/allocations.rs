//! table allocations checks.
use crate::support::tables::builder::*;
use crate::support::tables::fake::CountingStore;
use dhat::Profiler;
use ryo_table::table::types::{CellKind, CellWord, RowNumber};
use ryo_table::table_read::interface::TableReadServicePort as _;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;

/// The retained constructor ignores pooled room and reserves exact space.
#[test]
fn a_retained_table_reads_as_written() {
    if !crate::isolated(concat!(
        module_path!(),
        "::",
        stringify!(a_retained_table_reads_as_written)
    )) {
        return;
    }
    let _profile = Profiler::builder().testing().build();
    let mut store = CountingStore::default();
    let schema = shape(&[CellKind::Number; 2]);
    let big = written(&mut store, &schema, 10000);
    store.release(big);
    let retained = crate::live_bytes();
    let before = crate::blocks();
    let mut writer = store.write_retained(&schema, 37.into());
    let delta = crate::blocks() - before;
    assert_eq!(delta, 3, "outer column array and one allocation per column");
    writer.row(&[1.into(), 2.into()]);
    let kept = writer.finish();
    assert_eq!(
        (kept.payload(0).1, kept.payload(1).1),
        (37, 37),
        "uses requested room"
    );
    assert_rows(&store.read(&kept), &[&[1, 2]]);
    drop(kept);
    assert_eq!(
        crate::live_bytes(),
        retained,
        "operation retains no new payload"
    );
}

/// A recursive consumer owns its iterator while mutating the store.
#[test]
fn keys_survive_one_batched_probe() {
    fn probe(
        store: &mut CountingStore,
        mut keys: impl Iterator<Item = CellWord>,
        result: &mut Vec<CellWord>,
    ) {
        if let Some(key) = keys.next() {
            let temp = written(store, &shape(&[CellKind::Number]), 1);
            store.release(temp);
            result.push(key);
            probe(store, keys, result);
        }
    }
    if !crate::isolated(concat!(
        module_path!(),
        "::",
        stringify!(keys_survive_one_batched_probe)
    )) {
        return;
    }
    let _profile = Profiler::builder().testing().build();
    let mut store = CountingStore::default();
    let schema = shape(&[CellKind::Number; 2]);
    for data in [
        &[&[3, 73][..], &[1, 7], &[3, 17], &[2, 82]][..],
        &[&[3, 99][..], &[1, 73], &[2, 4]],
    ] {
        let table = rows(&mut store, &schema, data);
        let keys = store.each_key(&table, 0.into());
        assert_eq!(keys.len(), 3, "sorted distinct cardinality");
        let mut clone = keys.clone();
        assert_eq!(clone.next(), Some(1.into()), "independent first");
        assert_eq!(keys.len(), 3, "original cursor unchanged");
        let mut result = Vec::new();
        probe(&mut store, keys, &mut result);
        assert_eq!(result, numbers(&[1, 2, 3]), "recursive probe order");
        drop(clone);
        let before = crate::blocks();
        let warm = store.each_key(&table, 0.into());
        assert_eq!(crate::blocks(), before, "warm backing reused");
        drop(warm);
    }
}

/// The posting stored on first use remains borrowed on subsequent queries.
#[test]
fn rows_of_borrows_the_rows_of_one_key() {
    if !crate::isolated(concat!(
        module_path!(),
        "::",
        stringify!(rows_of_borrows_the_rows_of_one_key)
    )) {
        return;
    }
    let _profile = Profiler::builder().testing().build();
    let mut store = CountingStore::default();
    let schema = shape(&[CellKind::Number]);
    let table = rows(&mut store, &schema, &[&[9], &[3], &[9]]);
    let read = store.read(&table);
    let first = read.rows_of(0.into(), 9.into()).0;
    assert_eq!(first, [0, 2].map(RowNumber::from), "matching ordinals");
    let before = crate::blocks();
    assert!(
        std::ptr::eq(first, read.rows_of(0.into(), 9.into()).0),
        "same posting list"
    );
    assert!(read.rows_of(0.into(), 1.into()).0.is_empty(), "missing key");
    assert_eq!(crate::blocks(), before, "warm lookup");
}

/// One gather, distinct and release allocate per set.
#[test]
fn set_calls_allocate_per_set_not_per_cell() {
    if !crate::isolated(concat!(
        module_path!(),
        "::",
        stringify!(set_calls_allocate_per_set_not_per_cell)
    )) {
        return;
    }
    let _profile = Profiler::builder().testing().build();
    let mut measured = None;
    for count in [1000, 4000, 100_000] {
        let mut store = CountingStore::default();
        let schema = shape(&[CellKind::Number]);
        let table = written(&mut store, &schema, count);
        let selection: Vec<_> = (0..ord(count)).map(RowNumber::from).collect();
        let mut pass = || {
            let mut writer = store.write(&schema, count.into());
            writer.gather(
                projection(
                    &store.read(&table),
                    [0.into()].into_iter(),
                    selection.iter().copied(),
                ),
                selection.len().into(),
            );
            let out = store.distinct(writer.finish());
            store.release(out);
        };
        pass();
        let before = crate::blocks();
        pass();
        let delta = crate::blocks() - before;
        if let Some(previous) = measured {
            assert_eq!(previous, delta, "constant allocations at {count}");
        }
        measured = Some(delta);
    }
}

/// Warm a pool with exactly the same shape and work before taking each delta.
#[test]
fn write_release_allocations_are_equal_at_n_and_4n() {
    if !crate::isolated(concat!(
        module_path!(),
        "::",
        stringify!(write_release_allocations_are_equal_at_n_and_4n)
    )) {
        return;
    }
    let _profile = Profiler::builder().testing().build();
    let calls = |count| {
        let mut store = CountingStore::default();
        let schema = shape(&[CellKind::Number]);
        for _ in 0_i32..2_i32 {
            let table = written(&mut store, &schema, count);
            store.release(table);
        }
        let before = crate::blocks();
        let table = written(&mut store, &schema, count);
        store.release(table);
        crate::blocks() - before
    };
    let count = calls(1000);
    assert_eq!(count, calls(4000), "warm write/release at 4N");
    assert_eq!(count, calls(100_000), "warm write/release stress");
}

/// Verify that the process allocator observes one retained allocation.
#[test]
fn local_table_allocation_checks() {
    if !crate::isolated(concat!(module_path!(), "::local_table_allocation_checks")) {
        return;
    }
    let _profile = Profiler::builder().testing().build();
    let before = crate::blocks();
    let allocation = std::hint::black_box(Box::new(9_u64));
    assert_eq!(crate::blocks(), before + 1);
    assert_eq!(*allocation, 9);
}
