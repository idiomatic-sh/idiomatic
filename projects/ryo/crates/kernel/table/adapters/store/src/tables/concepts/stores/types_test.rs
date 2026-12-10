//! Unit tests for `Stores` factory construction and cloning.

use super::types::Stores;
use crate::column_pool::service::ColumnPoolService;
use instrumentation::Off;

#[test]
fn stores_new_and_clone_preserve_handles() {
    let stores = Stores::new(ColumnPoolService::new(Off), Off);
    let cloned = stores.clone();
    let _handles = (cloned.pool(), cloned.instruments());
}
