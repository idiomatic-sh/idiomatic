//! Verify all emitted table forms retain the shared worker resources.
use crate::ColumnPoolService;
use crate::tables::types_test::test_shape;
use instrumentation::Off;
use ryo_table::{
    CellKind, Count, StoreFactory as _, TableFill as _, TableWrite as _, Tables as _, WorkerShare,
};
use std::rc::Rc;

#[test]
fn filled_and_written_tables_share_the_allocating_worker() {
    let mut store =
        crate::tables::types_test::worker_builder::stores(ColumnPoolService::new(Off), Off)
            .worker(WorkerShare(Count::from(1)));
    let prepared = store.prepare(&test_shape(&[("id", CellKind::Number)]));
    let mut writer = store.write(&prepared, 1_usize.into());
    writer.row(&[3_u64.into()]);
    let written = writer.finish();
    let mut fill = store.write_filled(&prepared);
    fill.column(vec![3_u64.into()]);
    let validated = store.filled(fill).expect("one column");
    let filled = store.bound(&validated);
    assert!(Rc::ptr_eq(
        &written.inner_rc().expect("written").context,
        &filled.inner_rc().expect("filled").context
    ));
}
