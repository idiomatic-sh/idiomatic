//! Lazy column index creation and lookup over `ryo_table::IndexBuilder` via `IndexService`.

use super::interface::KeptIndexesServicePort;
use super::types::{KeptIndexEntry, KeptIndexes};
use crate::tables::constants::{
    MAX_INDEX_RETAINED_CELLS, MAX_INDEX_SPARE_ROWS, MIN_INDEX_RETAINED_CELLS, MIN_INDEX_SPARE_ROWS,
};
use crate::tables::types::{StoreCount, StorePoint};
use instrumentation::{Instruments, MeasurementCount};
use ryo_table::row_lookup::interface::{FilePostingsServicePort as _, RowLookupServicePort};
use ryo_table::row_lookup::types::{ColumnIndex, IndexKey, IndexSpare};
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellWord, Count, MatchedRows, RowCount};
use ryo_table::tables::types::WorkerShare;
use std::cell::{Cell, OnceCell, RefCell};

/// Build and reuse per-column row indexes within a `WorkerShare`-scaled retention budget.
pub(super) struct KeptIndexesService<I, L>
where
    I: Instruments,
    L: RowLookupServicePort,
{
    /// Injected lookup holding mutable spare posting buffers for `build`/`recycle`.
    lookup: RefCell<L>,
    /// Read-only clone of `lookup` for zero-borrow `rows_for` probes on hot join loops.
    reader: L,
    /// Share-scaled maximum row count eligible to reuse the worker's persistent `IndexSpare`.
    max_spare_rows: RowCount,
    /// Share-scaled ceiling on cumulative cells retained inside `lookup`'s `IndexSpare`.
    max_retained_cells: Count,
    /// Last observed retained cell count in `lookup`, decremented as builds consume buffers.
    retained_cells: Cell<Count>,
    /// Injected instruments.
    instruments: I,
}
impl<I, L> KeptIndexesService<I, L>
where
    I: Instruments,
    L: RowLookupServicePort,
{
    /// Retain this worker's configured inputs and scale `IndexSpare` retention caps by `share`.
    pub(super) fn new(lookup: L, share: WorkerShare, instruments: I) -> Self {
        let workers = usize::from(share.0).max(1);
        let max_spare_rows =
            RowCount::from((MAX_INDEX_SPARE_ROWS / workers).max(MIN_INDEX_SPARE_ROWS));
        let max_retained_cells =
            Count::from((MAX_INDEX_RETAINED_CELLS / workers).max(MIN_INDEX_RETAINED_CELLS));
        Self {
            reader: lookup.clone(),
            lookup: RefCell::new(lookup),
            max_spare_rows,
            max_retained_cells,
            retained_cells: Cell::new(Count::from(0)),
            instruments,
        }
    }
}
impl<I, L> KeptIndexesServicePort for KeptIndexesService<I, L>
where
    I: Instruments,
    L: RowLookupServicePort,
{
    fn new_kept(&self, width: Count) -> KeptIndexes {
        KeptIndexes {
            slots: core::iter::repeat_with(OnceCell::new)
                .take(usize::from(width))
                .collect(),
        }
    }
    fn get_or_build<'a, K>(
        &self,
        kept: &'a KeptIndexes,
        column: ColumnNumber,
        keys: K,
    ) -> Result<&'a ColumnIndex, ColumnNumber>
    where
        K: ExactSizeIterator<Item = IndexKey>,
    {
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        let slot = kept.slots.get(col_idx).ok_or(column)?;
        let entry = slot.get_or_init(|| {
            let start = self.instruments.enter(StorePoint::ReaderIndex.into());
            let key_iter = keys;
            let row_count = key_iter.len();
            let index = if row_count <= usize::from(self.max_spare_rows) {
                let current = usize::from(self.retained_cells.get());
                self.retained_cells
                    .set(Count::from(current.saturating_sub(row_count)));
                self.lookup.borrow_mut().build(key_iter)
            } else {
                let lookup = self.lookup.borrow();
                let mut transient = IndexSpare::default();
                L::File::from((&*lookup, &mut transient)).build(key_iter)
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
        Ok(&entry.index)
    }
    fn get_or_build_slice<'a>(
        &self,
        kept: &'a KeptIndexes,
        column: ColumnNumber,
        keys: &[CellWord],
    ) -> Result<&'a ColumnIndex, ColumnNumber> {
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        let slot = kept.slots.get(col_idx).ok_or(column)?;
        let entry = slot.get_or_init(|| {
            let start = self.instruments.enter(StorePoint::ReaderIndex.into());
            let row_count = keys.len();
            let index = if row_count <= usize::from(self.max_spare_rows) {
                let current = usize::from(self.retained_cells.get());
                self.retained_cells
                    .set(Count::from(current.saturating_sub(row_count)));
                self.lookup.borrow_mut().build_slice(keys)
            } else {
                let lookup = self.lookup.borrow();
                let mut transient = IndexSpare::default();
                L::File::from((&*lookup, &mut transient)).build_slice(keys)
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
        Ok(&entry.index)
    }
    #[inline]
    fn rows_for<'a>(&self, index: &'a ColumnIndex, key: CellWord) -> MatchedRows<'a> {
        self.reader.get(index, IndexKey::from(u64::from(key)))
    }
    fn recycle(&self, kept: &mut KeptIndexes) {
        let max_rows = usize::from(self.max_spare_rows);
        let max_cells = usize::from(self.max_retained_cells);
        for slot in &mut kept.slots {
            if let Some(entry) = slot.take()
                && usize::from(entry.rows) <= max_rows
                && usize::from(self.retained_cells.get()) < max_cells
            {
                let retained = self.lookup.borrow_mut().give_back(entry.index);
                self.retained_cells.set(retained);
            }
        }
    }
}
