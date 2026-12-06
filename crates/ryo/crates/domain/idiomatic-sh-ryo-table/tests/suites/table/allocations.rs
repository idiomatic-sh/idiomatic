//! table allocations checks.
use crate::blocks;
use crate::support::tables::builder::*;
use crate::support::tables::fake::CountingStore;
use ryo_table::table::service as table;
use ryo_table::{
    CellKind, CellWord, ColumnRead as _, RowNumber, StoredRead as _, TableRead as _,
    TableWrite as _, Tables as _,
};
use std::rc::Rc;

mod fill;
mod handoff;
mod projection;
/// Cloning adds only a reference.
#[test]
fn a_cloned_table_shares_its_cells() {
    if !crate::isolated(concat!(
        module_path!(),
        "::",
        stringify!(a_cloned_table_shares_its_cells)
    )) {
        return;
    }
    let _profile = dhat::Profiler::builder().testing().build();
    let mut store =
        <crate::support::store_factory::fake::Factory as ryo_table::StoreFactory>::worker(
            &crate::support::store_factory::fake::Factory,
            ryo_table::WorkerShare(1.into()),
        );
    let table = written(&mut store, &shape(&[CellKind::Number]), 100_000);
    let before = blocks();
    let clone = Rc::clone(&table);
    assert_eq!(blocks(), before, "clone allocations");
    store.release(table);
    assert_eq!(
        store.read(&clone).cell(99999.into(), 0.into()),
        99999.into(),
        "surviving row"
    );
}

/// Count allocations in the transfer and validation windows independently.
#[test]
fn a_fill_reuses_its_spare() {
    if !crate::isolated(concat!(
        module_path!(),
        "::",
        stringify!(a_fill_reuses_its_spare)
    )) {
        return;
    }
    fill::a_fill_reuses_its_spare();
}

/// Mixed asks contribute to one threshold per column.
#[test]
fn a_filled_node_or_symbol_column_is_translated_once() {
    if !crate::isolated(concat!(
        module_path!(),
        "::",
        stringify!(a_filled_node_or_symbol_column_is_translated_once)
    )) {
        return;
    }
    fill::a_filled_node_or_symbol_column_is_translated_once();
}

/// Exercise retained columns, source namespaces, absent and error propagation.
#[test]
fn a_packed_table_reads_as_its_table() {
    if !crate::isolated(concat!(
        module_path!(),
        "::",
        stringify!(a_packed_table_reads_as_its_table)
    )) {
        return;
    }
    handoff::a_packed_table_reads_as_its_table();
}

/// Compare per-piece overhead in an isolated measurement window before reading.
#[test]
fn a_population_reads_its_pieces_in_file_order() {
    if !crate::isolated(concat!(
        module_path!(),
        "::",
        stringify!(a_population_reads_its_pieces_in_file_order)
    )) {
        return;
    }
    fill::a_population_reads_its_pieces_in_file_order();
}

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
    let _profile = dhat::Profiler::builder().testing().build();
    let mut store = CountingStore::default();
    let schema = shape(&[CellKind::Number; 2]);
    let big = written(&mut store, &schema, 10000);
    store.release(big);
    let before = blocks();
    let mut writer = store.write_retained(&schema, 37.into());
    let delta = blocks() - before;
    assert_eq!(delta, 3, "outer column array and one allocation per column");
    writer.row(&[1.into(), 2.into()]);
    let kept = writer.finish();
    assert_eq!(
        (kept.payload(0).1, kept.payload(1).1),
        (37, 37),
        "uses requested room"
    );
    assert_rows(&store.read(&kept), &[&[1, 2]]);
}

/// A worker's pool lends a warm constant tail without allocating.
#[test]
fn constant_extend_reuses_room() {
    if !crate::isolated(concat!(
        module_path!(),
        "::",
        stringify!(constant_extend_reuses_room)
    )) {
        return;
    }
    projection::constant_extend_reuses_room();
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
    let _profile = dhat::Profiler::builder().testing().build();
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
        let before = blocks();
        let warm = store.each_key(&table, 0.into());
        assert_eq!(blocks(), before, "warm backing reused");
        drop(warm);
    }
}

/// Prepared shapes share all column metadata.
#[test]
fn prepare_allocates_the_same_for_two_and_two_hundred_columns() {
    if !crate::isolated(concat!(
        module_path!(),
        "::",
        stringify!(prepare_allocates_the_same_for_two_and_two_hundred_columns)
    )) {
        return;
    }
    let _profile = dhat::Profiler::builder().testing().build();
    let mut store = CountingStore::default();
    for width in [2, 200] {
        let schema = shape(&vec![CellKind::Number; width]);
        let before = blocks();
        let prepared = store.prepare(&schema);
        assert_eq!(blocks(), before, "reference-only prepare");
        assert!(
            std::ptr::eq(table::columns(&schema), table::columns(&prepared)),
            "shared metadata"
        );
    }
}

/// Owned and direct filled reads need no allocation.
#[test]
fn reading_n_cells_allocates_nothing() {
    if !crate::isolated(concat!(
        module_path!(),
        "::",
        stringify!(reading_n_cells_allocates_nothing)
    )) {
        return;
    }
    let _profile = dhat::Profiler::builder().testing().build();
    let mut store = CountingStore::default();
    assert_eq!(
        store.snapshot(),
        [0; 6],
        "start with fresh reader and writer counters"
    );
    let schema = shape(&[CellKind::Number, CellKind::Span, CellKind::Flag]);
    for count in [1000, 100_000] {
        let col: Vec<_> = (0..ord(count)).map(|row| u64::from(row).into()).collect();
        let filled =
            fill(&mut store, &schema, &[col.clone(), col.clone(), col]).expect("valid direct fill");
        let owned = written(&mut store, &schema, count);
        for table in [&owned, &filled] {
            let before = blocks();
            let read = store.read(table);
            for column in 0_u32..3 {
                let cursor = read.column(column.into());
                for row in 0..ord(count) {
                    let expected = CellWord::from(u64::from(row));
                    assert_eq!(read.cell(row.into(), column.into()), expected, "scalar");
                    assert_eq!(cursor.at(row.into()), expected, "cursor");
                }
            }
            assert_eq!(blocks(), before, "no read allocations at {count}");
        }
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
    let _profile = dhat::Profiler::builder().testing().build();
    let mut store = CountingStore::default();
    let schema = shape(&[CellKind::Number]);
    let table = rows(&mut store, &schema, &[&[9], &[3], &[9]]);
    let read = store.read(&table);
    let first = read.rows_of(0.into(), 9.into()).0;
    assert_eq!(first, [0, 2].map(RowNumber::from), "matching ordinals");
    let before = blocks();
    assert!(
        std::ptr::eq(first, read.rows_of(0.into(), 9.into()).0),
        "same posting list"
    );
    assert!(read.rows_of(0.into(), 1.into()).0.is_empty(), "missing key");
    assert_eq!(blocks(), before, "warm lookup");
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
    let _profile = dhat::Profiler::builder().testing().build();
    let mut measured = None;
    for count in [1000, 4000, 100_000] {
        let mut store = CountingStore::default();
        let schema = shape(&[CellKind::Number]);
        let table = written(&mut store, &schema, count);
        let selection: Vec<_> = (0..ord(count)).map(RowNumber::from).collect();
        let mut pass = || {
            let mut writer = store.write(&schema, count.into());
            writer.gather(&store.read(&table), &selection, &[0.into()]);
            let out = store.distinct(writer.finish());
            store.release(out);
        };
        pass();
        let before = blocks();
        pass();
        let delta = blocks() - before;
        if let Some(previous) = measured {
            assert_eq!(previous, delta, "constant allocations at {count}");
        }
        measured = Some(delta);
    }
}

/// Validate in provider order before admitting the first eligible symbol snapshot.
#[test]
fn validated_slot_binds_once() {
    if !crate::isolated(concat!(
        module_path!(),
        "::",
        stringify!(validated_slot_binds_once)
    )) {
        return;
    }
    projection::validated_slot_binds_once();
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
    let _profile = dhat::Profiler::builder().testing().build();
    let calls = |count| {
        let mut store = CountingStore::default();
        let schema = shape(&[CellKind::Number]);
        for _ in 0_i32..2_i32 {
            let table = written(&mut store, &schema, count);
            store.release(table);
        }
        let before = blocks();
        let table = written(&mut store, &schema, count);
        store.release(table);
        blocks() - before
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
    let _profile = dhat::Profiler::builder().testing().build();
    let before = blocks();
    let allocation = std::hint::black_box(Box::new(9_u64));
    assert_eq!(blocks(), before + 1);
    assert_eq!(*allocation, 9);
}
