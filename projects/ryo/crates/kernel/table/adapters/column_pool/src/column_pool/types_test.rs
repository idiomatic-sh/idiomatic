//! New thread slots have a full budget and no retained storage.
use super::constants::POOL_CELLS;
use super::types::{CellBudget, ThreadSlot};
#[test]
fn new_slot_has_full_budget() {
    let slot = ThreadSlot::default();
    assert_eq!(slot.pool.limit, CellBudget(POOL_CELLS));
    assert_eq!(slot.pool.cells, CellBudget(0));
    assert_eq!(slot.pool.retained_cells, CellBudget(0));
    assert!(slot.pool.buckets.iter().all(Vec::is_empty));
}
