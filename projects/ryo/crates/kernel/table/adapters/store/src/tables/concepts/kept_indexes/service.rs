//! Lazy column index creation and lookup over `ryo_table::IndexBuilder` via `IndexService`.

use super::types::KeptIndexes;
use crate::tables::types::{StoreCount, StorePoint};
use instrumentation::{Instruments, MeasurementCount};
use ryo_table::row_lookup::interface::RowLookupServicePort;
use ryo_table::row_lookup::types::ColumnIndex;
use ryo_table::row_lookup::types::IndexKey;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::Count;
use ryo_table::table::types::MatchedRows;
use std::cell::OnceCell;
use std::cell::RefCell;

use super::interface::KeptIndexesServicePort;

/// Build and reuse per-column row indexes.
pub(super) struct KeptIndexesService<I, L>
where
    I: Instruments,
    L: RowLookupServicePort,
{
    /// Injected lookup.
    lookup: RefCell<L>,
    /// Injected instruments.
    instruments: I,
}
impl<I, L> KeptIndexesService<I, L>
where
    I: Instruments,
    L: RowLookupServicePort,
{
    /// Retain this worker's configured inputs.
    pub(super) fn new(lookup: L, instruments: I) -> Self {
        Self {
            lookup: RefCell::new(lookup),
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
        Ok(slot.get_or_init(|| {
            let start = self.instruments.enter(StorePoint::ReaderIndex.into());
            let key_iter = keys;
            let row_count = key_iter.len();
            let index = self.lookup.borrow_mut().build(key_iter);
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
            index
        }))
    }
    fn rows_for<'a>(&self, index: &'a ColumnIndex, key: CellWord) -> MatchedRows<'a> {
        self.lookup
            .borrow()
            .get(index, IndexKey::from(u64::from(key)))
    }
    fn recycle(&self, kept: &mut KeptIndexes) {
        for slot in &mut kept.slots {
            if let Some(index) = slot.take() {
                let _retained = self.lookup.borrow_mut().give_back(index);
            }
        }
    }
}
