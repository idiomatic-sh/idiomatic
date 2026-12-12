//! Lazy column index creation and lookup over `ryo_table::IndexBuilder` via `IndexService`.

use super::types::{KeptIndexEntry, KeptIndexes};
use crate::tables::concepts::worker_room::types::WorkerRoom;
use crate::tables::types::{StoreCount, StorePoint};
use instrumentation::{Instruments, MeasurementCount};
use ryo_table::row_lookup::service::get;
use ryo_table::{
    CellWord, ColumnIndex, ColumnNumber, Count, IndexBuilder, IndexKey, IndexSpare, MatchedRows,
    RowCount,
};
use std::cell::OnceCell;
use std::rc::Rc;

/// Lazily allocates, builds, and caches per-column row indexes using the worker's room and instruments.
#[derive(Debug)]
pub(crate) struct IndexService<I> {
    /// Worker room supplying recycled index-building buffers.
    room: Rc<WorkerRoom>,
    /// Measuring adapter recording index build points.
    instruments: I,
}

impl<I> IndexService<I> {
    /// Constructs an index service over `room` and `instruments`.
    #[must_use = "discarding the index service drops its room and measuring adapter"]
    pub(crate) const fn new(room: Rc<WorkerRoom>, instruments: I) -> Self {
        Self { room, instruments }
    }

    /// Allocates empty lazy index slots for `width` columns without building any index yet.
    #[must_use = "discarding the index table drops its lazy slots"]
    pub(crate) fn new_kept(&self, width: Count) -> KeptIndexes {
        KeptIndexes {
            slots: core::iter::repeat_with(OnceCell::new)
                .take(usize::from(width))
                .collect(),
            room: Rc::clone(&self.room),
        }
    }
}

impl<I: Instruments> IndexService<I> {
    /// Gets or lazily builds the `ColumnIndex` for `column` using the exact-size key iterator.
    pub(crate) fn get_or_build<'a, K>(
        &self,
        kept: &'a KeptIndexes,
        column: ColumnNumber,
        keys: impl FnOnce() -> K,
    ) -> Option<&'a ColumnIndex>
    where
        K: ExactSizeIterator<Item = IndexKey>,
    {
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        let slot = kept.slots.get(col_idx)?;
        let entry = slot.get_or_init(|| {
            let start = self.instruments.enter(StorePoint::ReaderIndex.into());
            let key_iter = keys();
            let row_count = key_iter.len();
            let builder = IndexBuilder::new(self.instruments.clone());
            let max_rows = usize::from(kept.room.max_index_spare_rows());
            let index = if row_count <= max_rows {
                let mut spare = kept.room.index_spare.borrow_mut();
                builder.build(key_iter, &mut spare)
            } else {
                let mut transient = IndexSpare::default();
                builder.build(key_iter, &mut transient)
            };
            self.instruments.leave(
                start,
                &[
                    MeasurementCount {
                        name: StoreCount::RowsIn.into(),
                        value: u64::try_from(row_count).unwrap_or(u64::MAX).into(),
                    },
                    MeasurementCount {
                        name: StoreCount::RowsOut.into(),
                        value: u64::try_from(row_count).unwrap_or(u64::MAX).into(),
                    },
                ],
            );
            KeptIndexEntry {
                index,
                rows: RowCount::from(row_count),
            }
        });
        Some(&entry.index)
    }
}

/// Borrows the matching row ordinals for `key` from an already-built `ColumnIndex`.
#[inline]
#[must_use = "discarding matched rows drops the index lookup result"]
pub(crate) fn rows_for(index: &ColumnIndex, key: CellWord) -> MatchedRows<'_> {
    get(index, IndexKey::from(u64::from(key)))
}
