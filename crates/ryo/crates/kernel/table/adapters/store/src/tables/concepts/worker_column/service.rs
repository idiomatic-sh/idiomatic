//! `ColumnRead` implementation, `ColumnService` lent-column translation and `#[cfg(test)]` borrow observation.

use super::types::{ColumnCache, ColumnCursor, ReadAsks, WorkerColumn};
use crate::tables::concepts::packed_words::service as words_service;
use crate::tables::constants::{
    CELL_TRANSLATE_FACTOR, COLUMN_TRANSLATE_FACTOR, NODE_LOW_MASK, NULL, NULL_WORD, ROWS_IN,
    ROWS_OUT,
};
use crate::tables::types::StorePoint;
use instrumentation::{Instruments, MeasurementCount};
use ryo_table::table::service::run_word;
use ryo_table::{
    CellKind, CellWord, ColumnNumber, ColumnRead, Count, RowCount, RowNumber, WordMap,
};
use std::cell::{Cell, OnceCell};

/// Memory address of the last borrowed cell read in `#[cfg(test)]` zero-copy probes.
#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct CellAddr(pub usize);

/// Test-only counters proving direct slice borrow access without copying cells.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AccessCounts {
    /// Lent `cell()` hits reading directly from the provider column slice.
    pub fact_cell: Count,
    /// Lent `ColumnRead::at()` hits reading directly from the provider column slice.
    pub fact_at: Count,
    /// Owned `cell()` hits reading directly from the owned column slice.
    pub owned_cell: Count,
    /// Owned `ColumnRead::at()` hits reading directly from the owned column slice.
    pub owned_at: Count,
    /// Address of the last borrowed cell observed.
    pub last_addr: CellAddr,
}

#[cfg(test)]
impl Default for AccessCounts {
    fn default() -> Self {
        Self {
            fact_cell: Count::from(0),
            fact_at: Count::from(0),
            owned_cell: Count::from(0),
            owned_at: Count::from(0),
            last_addr: CellAddr(0),
        }
    }
}

#[cfg(test)]
thread_local! {
    static ACCESS_COUNTS: Cell<AccessCounts> = Cell::new(AccessCounts::default());
}

#[cfg(test)]
pub(crate) fn reset_access_counts() {
    ACCESS_COUNTS.with(|counts| counts.set(AccessCounts::default()));
}

#[cfg(test)]
pub(crate) fn access_counts() -> AccessCounts {
    ACCESS_COUNTS.with(Cell::get)
}

#[cfg(test)]
pub(crate) fn record_owned_cell(cell_ref: &CellWord) {
    ACCESS_COUNTS.with(|counts| {
        let mut current = counts.get();
        current.owned_cell = Count::from(usize::from(current.owned_cell).saturating_add(1));
        current.last_addr = CellAddr(core::ptr::from_ref(cell_ref).addr());
        counts.set(current);
    });
}

#[cfg(test)]
pub(crate) fn record_fact_cell(cell_ref: &CellWord) {
    ACCESS_COUNTS.with(|counts| {
        let mut current = counts.get();
        current.fact_cell = Count::from(usize::from(current.fact_cell).saturating_add(1));
        current.last_addr = CellAddr(core::ptr::from_ref(cell_ref).addr());
        counts.set(current);
    });
}

#[cfg(test)]
fn record_owned_at(cell_ref: &CellWord) {
    ACCESS_COUNTS.with(|counts| {
        let mut current = counts.get();
        current.owned_at = Count::from(usize::from(current.owned_at).saturating_add(1));
        current.last_addr = CellAddr(core::ptr::from_ref(cell_ref).addr());
        counts.set(current);
    });
}

#[cfg(test)]
fn record_fact_at(cell_ref: &CellWord) {
    ACCESS_COUNTS.with(|counts| {
        let mut current = counts.get();
        current.fact_at = Count::from(usize::from(current.fact_at).saturating_add(1));
        current.last_addr = CellAddr(core::ptr::from_ref(cell_ref).addr());
        counts.set(current);
    });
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

/// Reads the word at `row` from a `ColumnCursor`.
#[inline]
#[must_use = "discarding the read cell drops the lookup result"]
pub(crate) fn cursor_at(cursor: ColumnCursor<'_>, row: RowNumber) -> CellWord {
    let row_idx = usize::try_from(u32::from(row)).unwrap_or(usize::MAX);
    match cursor {
        ColumnCursor::Owned(slice) => slice.get(row_idx).map_or(NULL_WORD, |cell| {
            #[cfg(test)]
            record_owned_at(cell);
            *cell
        }),
        ColumnCursor::Numbers(slice) => slice.get(row_idx).map_or(NULL_WORD, |cell| {
            #[cfg(test)]
            record_fact_at(cell);
            *cell
        }),
        ColumnCursor::Nodes(slice) => slice
            .get(row_idx)
            .copied()
            .map_or(NULL_WORD, translate_node),
        ColumnCursor::Words(slice, map) => slice
            .get(row_idx)
            .copied()
            .map_or(NULL_WORD, |word| run_word(map, word)),
        ColumnCursor::Packed(packed) => words_service::at(packed, row),
        ColumnCursor::Empty => NULL_WORD,
    }
}

/// Translates lent columns and manages threshold-triggered per-column caches.
#[derive(Debug)]
pub(crate) struct ColumnService<I> {
    /// Measuring adapter recording full-column translation points.
    instruments: I,
}

impl<I> ColumnService<I> {
    /// Constructs a column service backed by `instruments`.
    #[must_use = "discarding the column service drops its measuring adapter"]
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Translates an entire lent column into owned run-namespace words in one typed pass.
    fn translate_all(&self, cursor: ColumnCursor<'_>, rows: RowCount) -> Vec<CellWord>
    where
        I: Instruments,
    {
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
                        .map(|word| run_word(map, word)),
                );
            }
            ColumnCursor::Owned(slice) | ColumnCursor::Numbers(slice) => {
                translated.extend_from_slice(slice.get(..row_len).unwrap_or(slice));
            }
            ColumnCursor::Packed(words) => words_service::append(words, rows, &mut translated),
            ColumnCursor::Empty => {}
        }
        self.instruments.leave(
            start,
            &[
                MeasurementCount {
                    name: ROWS_IN,
                    value: u64::try_from(row_len).unwrap_or(u64::MAX).into(),
                },
                MeasurementCount {
                    name: ROWS_OUT,
                    value: u64::try_from(translated.len()).unwrap_or(u64::MAX).into(),
                },
            ],
        );
        translated
    }

    /// Reads one cell of a lent column, installing a full translation once `asked * 8 >= rows`.
    #[inline]
    pub(crate) fn lent_cell(
        &self,
        cache: &ColumnCache,
        column: ColumnNumber,
        row: RowNumber,
        slice: &[CellWord],
        kind: CellKind,
        words: Option<&WordMap>,
    ) -> CellWord
    where
        I: Instruments,
    {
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
        match cursor {
            ColumnCursor::Numbers(cells) => cells.get(row_idx).map_or(NULL_WORD, |cell| {
                #[cfg(test)]
                record_fact_cell(cell);
                *cell
            }),
            ColumnCursor::Nodes(cells) => cells
                .get(row_idx)
                .copied()
                .map_or(NULL_WORD, translate_node),
            ColumnCursor::Words(cells, map) => cells
                .get(row_idx)
                .copied()
                .map_or(NULL_WORD, |word| run_word(map, word)),
            ColumnCursor::Owned(cells) => cells.get(row_idx).copied().unwrap_or(NULL_WORD),
            ColumnCursor::Packed(packed) => words_service::at(packed, row),
            ColumnCursor::Empty => NULL_WORD,
        }
    }

    /// Opens a cursor on a lent column, installing a full translation once `asked * 4 >= rows`.
    #[inline]
    pub(crate) fn lent_column<'c>(
        &self,
        cache: &'c ColumnCache,
        column: ColumnNumber,
        slice: &'c [CellWord],
        kind: CellKind,
        words: Option<&'c WordMap>,
    ) -> WorkerColumn<'c>
    where
        I: Instruments,
    {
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

impl<I: Instruments> Clone for ColumnService<I> {
    fn clone(&self) -> Self {
        Self {
            instruments: self.instruments.clone(),
        }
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

impl ColumnRead for WorkerColumn<'_> {
    #[inline]
    fn at(&self, row: RowNumber) -> CellWord {
        cursor_at(self.cursor(), row)
    }
}
