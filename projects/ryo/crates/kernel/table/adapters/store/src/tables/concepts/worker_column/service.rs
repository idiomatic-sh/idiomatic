//! `ColumnReadServicePort` implementation and `ColumnService` lent-column translation.

use super::types::{ColumnCache, ColumnCursor, ReadAsks, WorkerColumn};
use crate::tables::concepts::packed_words as words_service;
use crate::tables::concepts::worker_room::types::PieceBlock;
use crate::tables::constants::{
    CELL_TRANSLATE_FACTOR, COLUMN_TRANSLATE_FACTOR, NODE_LOW_MASK, NULL, NULL_WORD,
};
use crate::tables::types::{StoreCount, StorePoint};
use instrumentation::{Instruments, MeasurementCount};

use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::ColumnNumber;
use ryo_table::table::types::Count;
use ryo_table::table::types::RowCount;
use ryo_table::table::types::RowNumber;
use ryo_table::table::types::WordMap;
use std::cell::{Cell, OnceCell};
use std::rc::Rc;

impl<'c> WorkerColumn<'c> {
    /// Wraps an internal `ColumnCursor` as a public `WorkerColumn`.
    #[inline]
    #[must_use = "discarding the column cursor drops the column view"]
    pub(crate) const fn from_cursor(cursor: ColumnCursor<'c>) -> Self {
        Self(cursor)
    }

    /// Returns the underlying cursor variant.
    #[inline]
    #[must_use = "discarding the cursor drops the column view"]
    pub(crate) const fn cursor(self) -> ColumnCursor<'c> {
        self.0
    }
}

/// Creates a fresh per-column translation cache for `width` columns.
#[must_use = "discarding the column cache drops its lazy translation slots"]
pub(crate) fn new_cache(width: Count) -> ColumnCache {
    let count = usize::from(width);
    ColumnCache {
        cells: core::iter::repeat_with(OnceCell::new).take(count).collect(),
        reads: core::iter::repeat_with(|| Cell::new(ReadAsks(0)))
            .take(count)
            .collect(),
    }
}

/// Strips the high file half from a lent `Node` cell while preserving `NULL`.
#[inline]
#[must_use = "discarding the translated node drops the stripped local ordinal"]
pub(crate) fn translate_node(word: CellWord) -> CellWord {
    let raw = u64::from(word);
    if raw == NULL {
        NULL_WORD
    } else {
        CellWord::from(raw & NODE_LOW_MASK)
    }
}

/// Wraps an internal `ColumnCursor` as a public `WorkerColumn`.
#[inline]
#[must_use = "discarding the column cursor drops the column view"]
pub(crate) const fn wrap(cursor: ColumnCursor<'_>) -> WorkerColumn<'_> {
    WorkerColumn::from_cursor(cursor)
}

/// Decodes one cell at global ordinal `row` from a multi-piece population without materializing.
#[inline]
#[must_use = "discarding the read cell drops the lookup result"]
pub(crate) fn population_at(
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
            words_service::at(&stored.words, RowNumber::from(local))
        })
    } else {
        NULL_WORD
    }
}

/// Reads the word at `row` from a `ColumnCursor`.
#[inline]
#[must_use = "discarding the read cell drops the lookup result"]
pub(crate) fn cursor_at(cursor: ColumnCursor<'_>, row: RowNumber) -> CellWord {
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
                words_service::at(packed, row)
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

use super::interface::WorkerColumnServicePort;

/// Read and lazily translate borrowed provider data.
pub(super) struct WorkerColumnService<I>
where
    I: Instruments,
{
    /// Injected instruments.
    instruments: I,
}
impl<I> WorkerColumnService<I>
where
    I: Instruments,
{
    /// Retain this worker's configured inputs.
    pub(super) fn new(instruments: I) -> Self {
        Self { instruments }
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
                words_service::append(
                    words,
                    RowCount::from(row_len.min(usize::from(piece_rows))),
                    &mut translated,
                );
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
                        words_service::append(&stored.words, RowCount::from(take), &mut translated);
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
    /// Reads one cell of a lent column, installing a full translation once `asked * 8 >= rows`.
    #[inline]
    fn lent_cell(
        &self,
        cache: &ColumnCache,
        column: ColumnNumber,
        row: RowNumber,
        slice: &[CellWord],
        kind: CellKind,
        words: Option<&WordMap>,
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
            && let (Some(reads), Some(slot)) = (cache.reads.get(col_idx), cache.cells.get(col_idx))
        {
            let asked = reads.get().0.saturating_add(1);
            reads.set(ReadAsks(asked));
            let asked_usize = usize::try_from(asked).unwrap_or(usize::MAX);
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
        words: Option<&'c WordMap>,
    ) -> WorkerColumn<'c> {
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        if let Some(slot) = cache.cells.get(col_idx)
            && let Some(cached) = slot.get()
        {
            return wrap(ColumnCursor::Owned(cached.as_slice()));
        }
        let cursor = lent_cursor(slice, kind, words);
        if matches!(cursor, ColumnCursor::Nodes(_) | ColumnCursor::Words(_, _))
            && let (Some(reads), Some(slot)) = (cache.reads.get(col_idx), cache.cells.get(col_idx))
        {
            let asked = reads.get().0.saturating_add(1);
            reads.set(ReadAsks(asked));
            let asked_usize = usize::try_from(asked).unwrap_or(usize::MAX);
            if asked_usize.saturating_mul(COLUMN_TRANSLATE_FACTOR) >= slice.len() {
                let cached =
                    slot.get_or_init(|| self.translate_all(cursor, RowCount::from(slice.len())));
                return wrap(ColumnCursor::Owned(cached.as_slice()));
            }
        }
        wrap(cursor)
    }
}
/// Constructs the untranslated lent cursor for a filled column.
#[inline]
#[must_use = "discarding the lent cursor drops the column view"]
pub(crate) fn lent_cursor<'c>(
    slice: &'c [CellWord],
    kind: CellKind,
    words: Option<&'c WordMap>,
) -> ColumnCursor<'c> {
    match kind {
        CellKind::Node => ColumnCursor::Nodes(slice),
        CellKind::Symbol => match words {
            Some(map) => ColumnCursor::Words(slice, map),
            None => ColumnCursor::Numbers(slice),
        },
        CellKind::File | CellKind::Span | CellKind::Number | CellKind::Flag => {
            ColumnCursor::Numbers(slice)
        }
    }
}

impl ColumnReadServicePort for WorkerColumn<'_> {
    #[inline]
    fn at(&self, row: RowNumber) -> CellWord {
        cursor_at(self.cursor(), row)
    }

    #[inline]
    fn direct_slice(&self) -> ryo_table::table::types::DirectSlice<'_> {
        match self.cursor() {
            ColumnCursor::Owned(slice) | ColumnCursor::Numbers(slice) => {
                ryo_table::table::types::DirectSlice::Contiguous(slice)
            }
            ColumnCursor::Nodes(_)
            | ColumnCursor::Words(_, _)
            | ColumnCursor::Packed(_, _)
            | ColumnCursor::Population { .. }
            | ColumnCursor::Empty => ryo_table::table::types::DirectSlice::Translated,
        }
    }
}
