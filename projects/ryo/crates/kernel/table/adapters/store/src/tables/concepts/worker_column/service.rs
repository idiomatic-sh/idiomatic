//! `ColumnReadServicePort` implementation and `ColumnService` lent-column translation.
use super::interface::WorkerColumnServicePort;
use super::types::WordTranslation;
use super::types::{CacheId, ColumnCache, ColumnCursor, NodeWord, ReadAsks};
use crate::tables::concepts::packed_words::types::{PackedCell, PackedPrefix};
use crate::tables::concepts::worker_room::types::PieceBlock;
use crate::tables::constants::{
    CELL_TRANSLATE_FACTOR, COLUMN_TRANSLATE_FACTOR, MAX_SPARE_ASK_BUFFERS, NODE_LOW_MASK, NULL,
    NULL_WORD,
};
use crate::tables::types::{StoreCount, StorePoint};
use instrumentation::{Instruments, MeasurementCount};
use rustc_hash::FxHashMap;
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, CellWord, Count, DirectSlice, RowCount, RowNumber};
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;

/// A `Copy` column cursor matched once per column for repeated row reads.
#[derive(Clone, Copy, Debug)]
pub(super) struct ColumnReader<'c>(pub(super) ColumnCursor<'c>);

impl<'c> From<ColumnCursor<'c>> for ColumnReader<'c> {
    fn from(cursor: ColumnCursor<'c>) -> Self {
        Self(cursor)
    }
}

impl From<NodeWord> for CellWord {
    fn from(NodeWord(word): NodeWord) -> Self {
        translate_node(word)
    }
}
/// Strips the high file half from a lent `Node` cell while preserving `NULL`.
#[inline]
#[must_use = "discarding the translated node drops the stripped local ordinal"]
fn translate_node(word: CellWord) -> CellWord {
    let raw = u64::from(word);
    if raw == NULL {
        NULL_WORD
    } else {
        CellWord::from(raw & NODE_LOW_MASK)
    }
}

/// Decodes one cell at global ordinal `row` from a multi-piece population without materializing.
#[inline]
#[must_use = "discarding the read cell drops the lookup result"]
fn population_at(
    pieces: &[Rc<PieceBlock>],
    offsets: &[RowNumber],
    column: ColumnNumber,
    row: RowNumber,
) -> CellWord {
    let after = offsets.partition_point(|&start| start <= row);
    let Some(piece_idx) = after.checked_sub(1) else {
        return NULL_WORD;
    };
    let (Some(piece), Some(&base)) = (pieces.get(piece_idx), offsets.get(piece_idx)) else {
        return NULL_WORD;
    };
    let Some(local) = u32::from(row).checked_sub(u32::from(base)) else {
        return NULL_WORD;
    };
    if usize::try_from(local).is_ok_and(|idx| idx < usize::from(piece.rows)) {
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        piece.columns.get(col_idx).map_or(NULL_WORD, |stored| {
            CellWord::from(PackedCell(&stored.words, RowNumber::from(local)))
        })
    } else {
        NULL_WORD
    }
}

/// Reads the word at `row` from a `ColumnCursor`.
#[inline]
#[must_use = "discarding the read cell drops the lookup result"]
fn cursor_at(cursor: ColumnCursor<'_>, row: RowNumber) -> CellWord {
    let row_idx = usize::try_from(u32::from(row)).unwrap_or(usize::MAX);
    match cursor {
        ColumnCursor::Owned(slice) | ColumnCursor::Numbers(slice) => {
            slice.get(row_idx).copied().unwrap_or(NULL_WORD)
        }
        ColumnCursor::Nodes(slice) => slice
            .get(row_idx)
            .copied()
            .map_or(NULL_WORD, translate_node),
        ColumnCursor::Words(slice, map) => slice.get(row_idx).copied().map_or(NULL_WORD, |word| {
            CellWord::from(u64::from(u32::from(map[word])))
        }),
        ColumnCursor::Packed(packed, rows) => {
            if row_idx < usize::from(rows) {
                CellWord::from(PackedCell(packed, row))
            } else {
                NULL_WORD
            }
        }
        ColumnCursor::Population {
            pieces,
            offsets,
            column,
        } => population_at(pieces, offsets, column, row),
        ColumnCursor::Empty => NULL_WORD,
    }
}

/// Read and lazily translate borrowed provider data.
pub(super) struct WorkerColumnService<I>
where
    I: Instruments,
{
    /// Next monotonic identifier assigned to a new `ColumnCache`.
    next_cache_id: Cell<CacheId>,
    /// Per-cache lent read counters triggering translation thresholds, removed on cache release.
    read_asks: RefCell<FxHashMap<CacheId, Vec<ReadAsks>>>,
    /// Recycled read-ask counter buffers reused across filled tables on this worker.
    spare_asks: RefCell<Vec<Vec<ReadAsks>>>,
    /// Injected instruments.
    instruments: I,
}
impl<I> WorkerColumnService<I>
where
    I: Instruments,
{
    /// Retain this worker's configured inputs.
    pub(super) fn new(instruments: I) -> Self {
        Self {
            next_cache_id: Cell::new(CacheId(0)),
            read_asks: RefCell::new(FxHashMap::default()),
            spare_asks: RefCell::new(Vec::new()),
            instruments,
        }
    }
    /// Number of live caches with tracked read-ask counters (for crate-internal leak tests).
    #[cfg(test)]
    pub(crate) fn tracked_caches(&self) -> Count {
        Count::from(self.read_asks.borrow().len())
    }
    /// Increments the lent read counter for `(cache, column)` and returns the updated ask count.
    fn record_ask(&self, cache: &ColumnCache, column: ColumnNumber) -> Option<ReadAsks> {
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        let width = cache.cells.len();
        if col_idx >= width {
            return None;
        }
        let mut asks = self.read_asks.borrow_mut();
        let counts = asks.entry(cache.id).or_insert_with(|| {
            let mut buf = self.spare_asks.borrow_mut().pop().unwrap_or_default();
            buf.resize(width, ReadAsks(0));
            buf
        });
        let entry = counts.get_mut(col_idx)?;
        entry.0 = entry.0.saturating_add(1);
        Some(*entry)
    }
    /// Translate an entire column once its probe threshold has been reached.
    fn translate_all(&self, cursor: ColumnCursor<'_>, rows: RowCount) -> Vec<CellWord> {
        let row_len = usize::from(rows);
        let start = self.instruments.enter(StorePoint::ReaderTranslate.into());
        let mut translated = Vec::with_capacity(row_len);
        match cursor {
            ColumnCursor::Nodes(slice) => {
                translated.extend(slice.iter().take(row_len).copied().map(translate_node));
            }
            ColumnCursor::Words(slice, map) => {
                translated.extend(
                    slice
                        .iter()
                        .take(row_len)
                        .copied()
                        .map(|word| CellWord::from(u64::from(u32::from(map[word])))),
                );
            }
            ColumnCursor::Owned(slice) | ColumnCursor::Numbers(slice) => {
                translated.extend_from_slice(slice.get(..row_len).unwrap_or(slice));
            }
            ColumnCursor::Packed(words, piece_rows) => {
                translated.extend([PackedPrefix(
                    words,
                    RowCount::from(row_len.min(usize::from(piece_rows))),
                )]);
            }
            ColumnCursor::Population { pieces, column, .. } => {
                let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
                for piece in pieces {
                    let remaining = row_len.saturating_sub(translated.len());
                    if remaining == 0 {
                        break;
                    }
                    let take = usize::from(piece.rows).min(remaining);
                    if let Some(stored) = piece.columns.get(col_idx) {
                        translated.extend([PackedPrefix(&stored.words, RowCount::from(take))]);
                    } else {
                        translated.resize(translated.len() + take, NULL_WORD);
                    }
                }
            }
            ColumnCursor::Empty => {}
        }
        self.instruments.leave(
            start,
            &[
                MeasurementCount {
                    name: StoreCount::RowsIn.into(),
                    value: u64::try_from(row_len).unwrap_or(u64::MAX).into(),
                },
                MeasurementCount {
                    name: StoreCount::RowsOut.into(),
                    value: u64::try_from(translated.len()).unwrap_or(u64::MAX).into(),
                },
            ],
        );
        translated
    }
}
impl<I> WorkerColumnServicePort for WorkerColumnService<I>
where
    I: Instruments,
{
    type Cursor<'c> = ColumnReader<'c>;
    fn new_cache(&self, width: Count) -> ColumnCache {
        let id = self.next_cache_id.get();
        self.next_cache_id.set(CacheId(id.0.wrapping_add(1)));
        ColumnCache {
            id,
            cells: core::iter::repeat_with(OnceCell::new)
                .take(usize::from(width))
                .collect(),
        }
    }
    fn release_cache(&self, cache: &ColumnCache) {
        let removed = {
            let mut asks = self.read_asks.borrow_mut();
            if asks.is_empty() {
                None
            } else {
                asks.remove(&cache.id)
            }
        };
        if let Some(mut counts) = removed {
            counts.clear();
            let mut spare = self.spare_asks.borrow_mut();
            if spare.len() < MAX_SPARE_ASK_BUFFERS {
                spare.push(counts);
            }
        }
    }
    /// Reads one cell of a lent column, installing a full translation once `asked * 8 >= rows`.
    #[inline]
    fn lent_cell(
        &self,
        cache: &ColumnCache,
        column: ColumnNumber,
        row: RowNumber,
        slice: &[CellWord],
        kind: CellKind,
        words: WordTranslation<'_>,
    ) -> CellWord {
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        let row_idx = usize::try_from(u32::from(row)).unwrap_or(usize::MAX);
        if let Some(slot) = cache.cells.get(col_idx)
            && let Some(cached) = slot.get()
        {
            return cached.get(row_idx).copied().unwrap_or(NULL_WORD);
        }
        let cursor = lent_cursor(slice, kind, words);
        if matches!(cursor, ColumnCursor::Nodes(_) | ColumnCursor::Words(_, _))
            && let (Some(asked), Some(slot)) =
                (self.record_ask(cache, column), cache.cells.get(col_idx))
        {
            let asked_usize = usize::try_from(asked.0).unwrap_or(usize::MAX);
            if asked_usize.saturating_mul(CELL_TRANSLATE_FACTOR) >= slice.len() {
                let cached =
                    slot.get_or_init(|| self.translate_all(cursor, RowCount::from(slice.len())));
                return cached.get(row_idx).copied().unwrap_or(NULL_WORD);
            }
        }
        cursor_at(cursor, row)
    }

    /// Opens a cursor on a lent column, installing a full translation once `asked * 4 >= rows`.
    #[inline]
    fn lent_column<'c>(
        &self,
        cache: &'c ColumnCache,
        column: ColumnNumber,
        slice: &'c [CellWord],
        kind: CellKind,
        words: WordTranslation<'c>,
    ) -> Self::Cursor<'c> {
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        if let Some(slot) = cache.cells.get(col_idx)
            && let Some(cached) = slot.get()
        {
            return Self::Cursor::from(ColumnCursor::Owned(cached.as_slice()));
        }
        let cursor = lent_cursor(slice, kind, words);
        if matches!(cursor, ColumnCursor::Nodes(_) | ColumnCursor::Words(_, _))
            && let (Some(asked), Some(slot)) =
                (self.record_ask(cache, column), cache.cells.get(col_idx))
        {
            let asked_usize = usize::try_from(asked.0).unwrap_or(usize::MAX);
            if asked_usize.saturating_mul(COLUMN_TRANSLATE_FACTOR) >= slice.len() {
                let cached =
                    slot.get_or_init(|| self.translate_all(cursor, RowCount::from(slice.len())));
                return Self::Cursor::from(ColumnCursor::Owned(cached.as_slice()));
            }
        }
        Self::Cursor::from(cursor)
    }
}
/// Constructs the untranslated lent cursor for a filled column.
#[inline]
#[must_use = "discarding the lent cursor drops the column view"]
fn lent_cursor<'c>(
    slice: &'c [CellWord],
    kind: CellKind,
    words: WordTranslation<'c>,
) -> ColumnCursor<'c> {
    match kind {
        CellKind::Node => ColumnCursor::Nodes(slice),
        CellKind::Symbol => match words {
            WordTranslation::Mapped(map) => ColumnCursor::Words(slice, map),
            WordTranslation::Original => ColumnCursor::Numbers(slice),
        },
        CellKind::File | CellKind::Span | CellKind::Number | CellKind::Flag => {
            ColumnCursor::Numbers(slice)
        }
    }
}

impl ColumnReadServicePort for ColumnReader<'_> {
    #[inline]
    fn at(&self, row: RowNumber) -> CellWord {
        cursor_at(self.0, row)
    }

    #[inline]
    fn direct_slice(&self) -> DirectSlice<'_> {
        match self.0 {
            ColumnCursor::Owned(slice) | ColumnCursor::Numbers(slice) => {
                DirectSlice::Contiguous(slice)
            }
            ColumnCursor::Nodes(_)
            | ColumnCursor::Words(_, _)
            | ColumnCursor::Packed(_, _)
            | ColumnCursor::Population { .. }
            | ColumnCursor::Empty => DirectSlice::Translated,
        }
    }
}
