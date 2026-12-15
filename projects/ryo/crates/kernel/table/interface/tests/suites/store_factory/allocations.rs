//! table allocations checks.
use crate::support::tables::builder::*;
use crate::{blocks, live_bytes};
use ryo_table::{
    stored_read::interface::StoredReadServicePort as _, table::types::CellKind,
    worker_tables::interface::WorkerTablesServicePort as _,
};
use std::rc::Rc;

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
        <crate::support::store_factory::fake::Factory as ryo_table::tables::interface::TablesServicePort>::worker(
            &crate::support::store_factory::fake::Factory,
            ryo_table::tables::types::WorkerShare(1.into()),
        );
    let table = written(&mut store, &shape(&[CellKind::Number]), 100_000);
    let before = blocks();
    let before_live = live_bytes();
    let clone = Rc::clone(&table);
    assert_eq!(blocks(), before, "clone allocations");
    assert_eq!(live_bytes(), before_live, "clone retained bytes");
    store.release(table);
    assert_eq!(
        store.read(&clone).cell(99999.into(), 0.into()),
        99999.into(),
        "surviving row"
    );
}
