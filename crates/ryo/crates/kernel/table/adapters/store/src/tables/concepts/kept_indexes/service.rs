//! Lazy column index creation and lookup over `ryo_table::IndexBuilder`.

use super::types::KeptIndexes;
use crate::tables::concepts::worker_column::service as column_service;
use crate::tables::concepts::worker_room::types::WorkerRoom;
use crate::tables::concepts::worker_table::types::{FilledInner, OwnedInner};
use crate::tables::constants::{ROWS_IN, ROWS_OUT};
use crate::tables::types::StorePoint;
use instrumentation::{Instruments, MeasurementCount};
use ryo_table::row_lookup::service::get;
use ryo_table::table::service::{columns, run_word};
use ryo_table::{
    CellKind, CellWord, ColumnIndex, ColumnNumber, Count, IndexBuilder, IndexKey, MatchedRows,
};
use std::cell::OnceCell;
use std::rc::Rc;

/// Allocates empty lazy index slots for `width` columns without building any index yet.
#[must_use = "discarding the index table drops its lazy slots"]
pub(crate) fn new_kept(width: Count, room: Rc<WorkerRoom>) -> KeptIndexes {
    KeptIndexes {
        slots: core::iter::repeat_with(OnceCell::new)
            .take(usize::from(width))
            .collect(),
        room,
    }
}

/// Gets or lazily builds the `ColumnIndex` for `column` using the exact-size key iterator.
pub(crate) fn get_or_build<'a, I, K>(
    kept: &'a KeptIndexes,
    column: ColumnNumber,
    instruments: &I,
    keys: impl FnOnce() -> K,
) -> Option<&'a ColumnIndex>
where
    I: Instruments,
    K: ExactSizeIterator<Item = IndexKey>,
{
    let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
    let slot = kept.slots.get(col_idx)?;
    Some(slot.get_or_init(|| {
        let start = instruments.enter(StorePoint::ReaderIndex.into());
        let key_iter = keys();
        let row_count = key_iter.len();
        let builder = IndexBuilder::new(instruments.clone());
        let mut spare = kept.room.index_spare.borrow_mut();
        let index = builder.build(key_iter, &mut spare);
        instruments.leave(
            start,
            &[
                MeasurementCount {
                    name: ROWS_IN,
                    value: u64::try_from(row_count).unwrap_or(u64::MAX).into(),
                },
                MeasurementCount {
                    name: ROWS_OUT,
                    value: u64::try_from(row_count).unwrap_or(u64::MAX).into(),
                },
            ],
        );
        index
    }))
}

/// Borrows the matching row ordinals for `key` from an already-built `ColumnIndex`.
#[inline]
#[must_use = "discarding matched rows drops the index lookup result"]
pub(crate) fn rows_for(index: &ColumnIndex, key: CellWord) -> MatchedRows<'_> {
    get(index, IndexKey::from(u64::from(key)))
}

/// Looks up `key` in an owned table's lazily-built column index.
pub(crate) fn owned_rows_of<'a, I>(
    owned: &'a OwnedInner,
    column: ColumnNumber,
    key: CellWord,
    instruments: &I,
) -> MatchedRows<'a>
where
    I: Instruments,
{
    let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
    let Some(col) = owned.columns.get(col_idx) else {
        return MatchedRows(&[]);
    };
    let rows = usize::from(owned.rows);
    let Some(index) = get_or_build(&owned.indexes, column, instruments, || {
        col.iter()
            .take(rows)
            .map(|&word| IndexKey::from(u64::from(word)))
    }) else {
        return MatchedRows(&[]);
    };
    rows_for(index, key)
}

/// Looks up `key` in a filled table's lazily-built column index (one-pass exact-size key iterator).
pub(crate) fn filled_rows_of<'a, I>(
    filled: &'a FilledInner,
    column: ColumnNumber,
    key: CellWord,
    instruments: &I,
) -> MatchedRows<'a>
where
    I: Instruments,
{
    let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
    let Some(col) = filled.columns.get(col_idx) else {
        return MatchedRows(&[]);
    };
    let kind = columns(&filled.shape)
        .get(col_idx)
        .map_or(CellKind::Number, |decl| decl.kind);
    let rows = usize::from(filled.rows);
    let index = if let Some(cached) = filled.cache.cells.get(col_idx).and_then(OnceCell::get) {
        get_or_build(&filled.indexes, column, instruments, || {
            cached
                .iter()
                .take(rows)
                .map(|&word| IndexKey::from(u64::from(word)))
        })
    } else {
        match kind {
            CellKind::Node => get_or_build(&filled.indexes, column, instruments, || {
                col.iter()
                    .take(rows)
                    .map(|&word| IndexKey::from(u64::from(column_service::translate_node(word))))
            }),
            CellKind::Symbol => match filled.word_map.get() {
                Some(map) => get_or_build(&filled.indexes, column, instruments, || {
                    col.iter()
                        .take(rows)
                        .map(|&word| IndexKey::from(u64::from(run_word(map, word))))
                }),
                None => get_or_build(&filled.indexes, column, instruments, || {
                    col.iter()
                        .take(rows)
                        .map(|&word| IndexKey::from(u64::from(word)))
                }),
            },
            CellKind::File | CellKind::Span | CellKind::Number | CellKind::Flag => {
                get_or_build(&filled.indexes, column, instruments, || {
                    col.iter()
                        .take(rows)
                        .map(|&word| IndexKey::from(u64::from(word)))
                })
            }
        }
    };
    index.map_or(MatchedRows(&[]), |built| rows_for(built, key))
}
