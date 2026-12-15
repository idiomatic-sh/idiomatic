//! `store_factory` contract checks.
use crate::support::store_factory::fake::Factory;
use crate::support::tables::builder::*;
use ryo_table::{
    table::types::CellKind, tables::interface::TablesServicePort as _, tables::types::WorkerShare,
    worker_tables::interface::WorkerTablesServicePort as _,
};

/// Each worker constructs and releases its own tables on its thread.
#[test]
fn worker_handles_keep_separate_tables() {
    let barrier = std::sync::Barrier::new(2);
    std::thread::scope(|threads| {
        let _first = threads.spawn(|| {
            let mut store = Factory.worker(WorkerShare(1.into()));
            let table = written(&mut store, &shape(&[CellKind::Number]), 1);
            let _ready = barrier.wait();
            store.release(table);
            let _released = barrier.wait();
        });
        let _second = threads.spawn(|| {
            let mut store = Factory.worker(WorkerShare(4.into()));
            let table = rows(&mut store, &shape(&[CellKind::Number]), &[&[83]]);
            let _ready = barrier.wait();
            let _released = barrier.wait();
            assert_rows(&store.read(&table), &[&[83]]);
        });
    });
}
