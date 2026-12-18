//! table allocations checks.
use crate::support::store_factory::fake::Factory;
use crate::support::tables::factory::*;
use dhat::Profiler;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::types::CellKind;
use ryo_table::tables::interface::TablesServicePort;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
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
    let _profile = Profiler::builder().testing().build();
    let mut store = <Factory as TablesServicePort>::worker(&Factory, WorkerShare(1.into()));
    let table = written(&mut store, &shape(&[CellKind::Number]), 100_000);
    let before = crate::blocks();
    let before_live = crate::live_bytes();
    let clone = Rc::clone(&table);
    assert_eq!(crate::blocks(), before, "clone allocations");
    assert_eq!(crate::live_bytes(), before_live, "clone retained bytes");
    store.release(table);
    assert_eq!(
        store.read(&clone).cell(99999.into(), 0.into()),
        99999.into(),
        "surviving row"
    );
}
