//! Exercise the table contract with real payloads in an isolated allocator process.
#![cfg(test)]

mod support;
use ryo_table::{CellKind, ColumnRead as _, StoredRead as _, TableRead as _, Tables as _};
use support::reads::{fill, numbers, shape, written};
use support::store::model::CountingStore;

/// The isolated allocation target owns the process allocator.
#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;

/// Total allocation calls measured since the profiler started.
fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

/// Warm a pool with exactly the same shape and work before taking each delta.
fn write_release_allocations_are_equal_at_n_and_4n() {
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

/// Calibrate all four disjoint counters using actual reads.
fn crossings_count_each_call_once() {
    let mut store = CountingStore::default();
    let schema = shape(&[CellKind::Number]);
    let raw = fill(&mut store, &schema, &[numbers(&[7])]).expect("valid fill");
    let owned = written(&mut store, &schema, 1);
    let fact = store.read(&raw);
    let normal = store.read(&owned);
    let column = 0.into();
    let row = 0.into();
    let before = store.snapshot();
    assert_eq!(fact.cell(row, column), 7.into(), "fact scalar");
    for _ in 0_i32..2_i32 {
        assert_eq!(fact.column(column).at(row), 7.into(), "fact cursor");
    }
    for _ in 0_i32..3_i32 {
        assert_eq!(normal.cell(row, column), 0.into(), "owned scalar");
    }
    for _ in 0_i32..4_i32 {
        assert_eq!(normal.column(column).at(row), 0.into(), "owned cursor");
    }
    let after = store.snapshot();
    let deltas: [usize; 6] = std::array::from_fn(|index| after[index] - before[index]);
    assert_eq!(
        deltas,
        [1, 2, 3, 4, 0, 0],
        "reads and independent set counters"
    );
    let [fact_cell, fact_at, owned_cell, owned_at, _, _] = deltas;
    assert_eq!(
        (fact_cell + owned_cell, fact_at + owned_at),
        (4, 6),
        "totals"
    );
}

#[test]
fn local_table_allocation_checks() {
    let _profile = dhat::Profiler::builder().testing().build();
    write_release_allocations_are_equal_at_n_and_4n();
    crossings_count_each_call_once();
    support::reads::run(Some(blocks));
}
