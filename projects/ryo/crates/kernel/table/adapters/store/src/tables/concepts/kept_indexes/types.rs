//! Per-table lazy column index storage.

use crate::tables::concepts::worker_room::types::WorkerRoom;
use ryo_table::{ColumnIndex, RowCount};
use std::cell::OnceCell;
use std::rc::Rc;

/// Cached `ColumnIndex` paired with its indexed row count for share-scaled `IndexSpare` recycling.
#[derive(Debug)]
pub(crate) struct KeptIndexEntry {
    /// Built column index.
    pub index: ColumnIndex,
    /// Number of indexed rows (used to avoid returning giant outlier indexes to `room.index_spare`).
    pub rows: RowCount,
}

/// Lazily-built column indexes for one table; dropping returns eligible indexes to `room.index_spare`.
#[derive(Debug)]
pub(crate) struct KeptIndexes {
    /// Per-column lazy index cells.
    pub slots: Vec<OnceCell<KeptIndexEntry>>,
    /// Worker room receiving recycled index buffers on drop.
    pub room: Rc<WorkerRoom>,
}

impl Drop for KeptIndexes {
    fn drop(&mut self) {
        let max_rows = usize::from(self.room.max_index_spare_rows());
        let mut spare = self.room.index_spare.borrow_mut();
        for slot in &mut self.slots {
            if let Some(entry) = slot.take()
                && usize::from(entry.rows) <= max_rows
            {
                ryo_table::row_lookup::service::give_back(entry.index, &mut spare);
            }
        }
    }
}
