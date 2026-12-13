//! Unit tests for `Stores` factory construction and cloning.

use crate::column_pool::service::ColumnPoolService;
use instrumentation::Off;
use ryo_table::{Count, StoreFactory as _, WorkerShare};

#[test]
fn stores_new_and_clone_preserve_handles() {
    let stores =
        crate::tables::types_test::worker_builder::stores(ColumnPoolService::new(Off), Off);
    let cloned = stores.clone();
    let limit = stores.pool.current_limit();
    let worker = cloned.worker(WorkerShare(Count::from(2)));
    assert_eq!(stores.pool.current_limit().0, limit.0 / 2);
    drop(worker);
    assert_eq!(stores.pool.current_limit(), limit);
}
