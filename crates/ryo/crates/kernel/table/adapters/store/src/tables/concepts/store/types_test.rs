//! Unit tests for `Store` type construction and accessors.

use super::types::Store;
use crate::column_pool::interface::ColumnPool as _;
use crate::column_pool::service::ColumnPoolService;
use crate::tables::concepts::worker_room::types::WorkerRoom;
use instrumentation::Off;
use ryo_table::{Count, WorkerShare};
use std::rc::Rc;

#[test]
fn store_from_parts_exposes_internal_handles() {
    let pool = ColumnPoolService::new(Off);
    let share = pool.share(WorkerShare(Count::from(1)));
    let room = Rc::new(WorkerRoom::default());
    let store = Store::from_parts(pool, Off, room, share);
    let _handles = (store.pool(), store.instruments(), store.room());
}
