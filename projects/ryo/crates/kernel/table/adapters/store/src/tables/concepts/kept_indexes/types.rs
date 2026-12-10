//! Per-table lazy column index storage.

use crate::tables::concepts::worker_room::types::WorkerRoom;
use ryo_table::ColumnIndex;
use std::cell::OnceCell;
use std::rc::Rc;

/// Lazily-built column indexes for one table; dropping returns every built index to `room.index_spare`.
#[derive(Debug)]
pub(crate) struct KeptIndexes {
    /// Per-column lazy index cells.
    pub slots: Vec<OnceCell<ColumnIndex>>,
    /// Worker room receiving recycled index buffers on drop.
    pub room: Rc<WorkerRoom>,
}

impl Drop for KeptIndexes {
    fn drop(&mut self) {
        let mut spare = self.room.index_spare.borrow_mut();
        for slot in &mut self.slots {
            if let Some(index) = slot.take() {
                ryo_table::row_lookup::service::give_back(index, &mut spare);
            }
        }
    }
}
