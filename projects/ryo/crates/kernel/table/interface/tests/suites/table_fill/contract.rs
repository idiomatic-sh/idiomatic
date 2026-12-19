//! table contract checks.
use crate::support::tables::factory::*;
use crate::support::tables::fake::CountingStore;
use ryo_table::{
    stored_read::interface::StoredReadServicePort as _, table::errors::TableError,
    table::types::CellKind, worker_tables::interface::WorkerTablesServicePort as _,
};

/// Check dimension errors before installing a snapshot.
#[test]
fn a_fill_of_the_wrong_shape_is_refused() {
    let mut store = CountingStore::default();
    let schema = shape(&[CellKind::Number; 2]);
    assert_eq!(
        fill(&mut store, &schema, &[numbers(&[1])]).expect_err("wrong width"),
        TableError::WrongColumnCount {
            filled: 1.into(),
            shape: 2.into()
        },
        "count"
    );
    assert_eq!(
        fill(&mut store, &schema, &[numbers(&[1]), numbers(&[])]).expect_err("wrong lengths"),
        TableError::UnequalColumnLengths,
        "length"
    );
    let empty = fill(&mut store, &schema, &[]).expect("empty fill");
    assert_eq!(usize::from(store.raw(&empty).rows()), 0, "empty rows");
    assert_eq!(usize::from(store.raw(&empty).width()), 2, "empty shape");
}

/// Post-fill binding installs the live dictionary including own ids.
#[test]
fn a_filled_symbol_cell_reads_as_its_run_word() {
    let mut store = CountingStore::default();
    let schema = shape(&[CellKind::Symbol, CellKind::Node]);
    let fact = fill(
        &mut store,
        &schema,
        &[
            numbers(&[0, 3, 0xffff_0017, u64::from(u32::MAX)]),
            numbers(&[(1_u64 << 32_i32) | 5, 7, 9, u64::MAX]),
        ],
    )
    .expect("valid fact");
    assert!(
        !fact.translated(0),
        "filled symbol cells initially use the borrowed dictionary"
    );
    assert!(
        fact.payload(0).1 >= 4,
        "the full source payload was retained"
    );
    store.bind_words(&fact, dictionary());
    assert_rows(
        &store.read(&store.bound(&fact)),
        &[&[11, 5], &[77, 7], &[88, 9], &[999, u64::MAX]],
    );
}
