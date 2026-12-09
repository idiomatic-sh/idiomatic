//! `Tables::distinct`, `Tables::each_key` and `DistinctKeys` iterator implementations.

use super::types::{DistinctKeys, DistinctKeysStorage, SharedKeyVec};
use crate::column_pool::interface::ColumnPool;
use crate::tables::concepts::packed_words::service as words_service;
use crate::tables::concepts::packed_words::types::Words;
use crate::tables::concepts::population::service::materialize;
use crate::tables::concepts::worker_column::service::translate_node;
use crate::tables::concepts::worker_room::service::take_key_scratch;
use crate::tables::concepts::worker_room::types::WorkerRoom;
use crate::tables::concepts::worker_table::service::from_owned;
use crate::tables::concepts::worker_table::types::{FilledInner, TableStorage, WorkerTable};
use crate::tables::constants::NULL_WORD;
use core::cmp::Ordering;
use instrumentation::Instruments;
use ryo_table::table::service::{columns, run_word};
use ryo_table::{CellKind, CellWord, ColumnNumber, Count, RowCount, RowNumber, Shape};
use std::cell::RefCell;
use std::rc::Rc;

/// Deduplicates rows of `table` in input order, reusing `WorkerRoom::distinct` scratch without cloning.
/// Returns `table` unchanged (zero heap allocations) when every row is already distinct.
#[must_use = "discarding the deduplicated table drops its pooled columns"]
pub(crate) fn distinct_table<P, I>(
    table: WorkerTable<P, I>,
    pool: &P,
    instruments: &I,
    room: &Rc<WorkerRoom>,
) -> WorkerTable<P, I>
where
    P: ColumnPool,
    I: Instruments,
{
    let Some(inner) = table.inner() else {
        return table;
    };
    let output = match &inner.storage {
        TableStorage::Owned(owned) => distinct_columns(
            &owned.shape,
            Count::from(owned.columns.len()),
            owned.rows,
            pool,
            instruments,
            room,
            |col, row| slice_cell_at(&owned.columns, col, row),
        ),
        TableStorage::Filled(filled) => distinct_columns(
            &filled.shape,
            Count::from(filled.columns.len()),
            filled.rows,
            pool,
            instruments,
            room,
            |col, row| filled_cell_at(filled, col, row),
        ),
        TableStorage::Population(pop) => {
            if usize::from(pop.rows) <= 1 {
                return table;
            }
            let full = materialize(pop, room, instruments);
            distinct_columns(
                &pop.shape,
                Count::from(full.columns.len()),
                full.rows,
                pool,
                instruments,
                room,
                |col, row| slice_cell_at(&full.columns, col, row),
            )
        }
    };
    output.unwrap_or(table)
}

/// Returns `Some(deduped)` when duplicates exist, or `None` when every row is already distinct.
fn distinct_columns<P, I>(
    shape: &Shape,
    width: Count,
    rows: RowCount,
    pool: &P,
    instruments: &I,
    room: &Rc<WorkerRoom>,
    cell: impl Fn(ColumnNumber, RowNumber) -> CellWord,
) -> Option<WorkerTable<P, I>>
where
    P: ColumnPool,
    I: Instruments,
{
    if usize::from(rows) <= 1 {
        return None;
    }
    let kept = compute_distinct_rows(width, rows, room, &cell);
    let output = if kept.len() == usize::from(rows) {
        None
    } else {
        Some(build_distinct_output(
            shape,
            width,
            &kept,
            pool,
            instruments,
            room,
            cell,
        ))
    };
    let mut returned = kept;
    returned.clear();
    room.distinct.borrow_mut().kept = returned;
    output
}

/// Reads one cell from a columnar slice table, defaulting to `NULL_WORD` out of range.
#[inline]
fn slice_cell_at(columns: &[Vec<CellWord>], col: ColumnNumber, row: RowNumber) -> CellWord {
    let col_idx = usize::try_from(u32::from(col)).unwrap_or(usize::MAX);
    let row_idx = usize::try_from(u32::from(row)).unwrap_or(usize::MAX);
    columns
        .get(col_idx)
        .and_then(|cells| cells.get(row_idx))
        .copied()
        .unwrap_or(NULL_WORD)
}

/// Computes distinct row ordinals in original source order by moving `room.distinct.kept` without cloning.
fn compute_distinct_rows(
    width: Count,
    rows: RowCount,
    room: &WorkerRoom,
    cell: impl Fn(ColumnNumber, RowNumber) -> CellWord,
) -> Vec<RowNumber> {
    let col_len = usize::from(width);
    let row_len = usize::from(rows);
    let mut scratch = room.distinct.borrow_mut();
    scratch.kept.clear();
    if col_len == 0 {
        if row_len > 0 {
            scratch.kept.push(RowNumber::from(0));
        }
        return core::mem::take(&mut scratch.kept);
    }
    if col_len == 1 {
        scratch.seen.clear();
        for row in 0..row_len {
            let row_num = RowNumber::from(u32::try_from(row).unwrap_or(u32::MAX));
            if scratch.seen.insert(cell(ColumnNumber::from(0), row_num)) {
                scratch.kept.push(row_num);
            }
        }
        return core::mem::take(&mut scratch.kept);
    }
    scratch.order.clear();
    scratch
        .order
        .extend((0..row_len).map(|row| RowNumber::from(u32::try_from(row).unwrap_or(u32::MAX))));
    scratch.order.sort_unstable_by(|&left_row, &right_row| {
        for col in 0..col_len {
            let col_num = ColumnNumber::from(u32::try_from(col).unwrap_or(u32::MAX));
            match cell(col_num, left_row).cmp(&cell(col_num, right_row)) {
                Ordering::Equal => {}
                Ordering::Less => return Ordering::Less,
                Ordering::Greater => return Ordering::Greater,
            }
        }
        left_row.cmp(&right_row)
    });
    let mut prev: Option<RowNumber> = None;
    let order = core::mem::take(&mut scratch.order);
    for &row in &order {
        let same = prev.is_some_and(|prior| {
            (0..col_len).all(|col| {
                let col_num = ColumnNumber::from(u32::try_from(col).unwrap_or(u32::MAX));
                cell(col_num, prior) == cell(col_num, row)
            })
        });
        if !same {
            scratch.kept.push(row);
            prev = Some(row);
        }
    }
    scratch.order = order;
    scratch.kept.sort_unstable();
    core::mem::take(&mut scratch.kept)
}

/// Copies the kept distinct row ordinals into a pooled output `WorkerTable`.
fn build_distinct_output<P, I>(
    shape: &Shape,
    source_width: Count,
    kept: &[RowNumber],
    pool: &P,
    instruments: &I,
    room: &Rc<WorkerRoom>,
    cell: impl Fn(ColumnNumber, RowNumber) -> CellWord,
) -> WorkerTable<P, I>
where
    P: ColumnPool,
    I: Instruments,
{
    let width = Count::from(columns(shape).len());
    let out_rows = RowCount::from(kept.len());
    let mut out_cols = pool.list(width);
    if usize::from(width) > 0 {
        pool.take(out_rows, width, &mut out_cols);
    }
    let mut dst_cols = out_cols.into_vec();
    for (col_idx, dst) in dst_cols
        .iter_mut()
        .enumerate()
        .take(usize::from(source_width))
    {
        let col_num = ColumnNumber::from(u32::try_from(col_idx).unwrap_or(u32::MAX));
        dst.extend(kept.iter().map(|&row| cell(col_num, row)));
    }
    from_owned(
        shape.clone(),
        out_rows,
        dst_cols,
        pool.clone(),
        instruments.clone(),
        Rc::clone(room),
    )
}

/// Translates one cell of a `FilledInner` in place without allocating or copying columns.
#[inline]
fn filled_cell_at(filled: &FilledInner, col: ColumnNumber, row: RowNumber) -> CellWord {
    let col_idx = usize::try_from(u32::from(col)).unwrap_or(usize::MAX);
    let row_idx = usize::try_from(u32::from(row)).unwrap_or(usize::MAX);
    let Some(raw) = filled
        .columns
        .get(col_idx)
        .and_then(|cells| cells.get(row_idx))
        .copied()
    else {
        return NULL_WORD;
    };
    let kind = columns(&filled.shape)
        .get(col_idx)
        .map_or(CellKind::Number, |decl| decl.kind);
    match kind {
        CellKind::Node => translate_node(raw),
        CellKind::Symbol => filled.word_map.get().map_or(raw, |map| run_word(map, raw)),
        CellKind::File | CellKind::Span | CellKind::Number | CellKind::Flag => raw,
    }
}

/// Builds a sorted unique `DistinctKeys` iterator for `column` of `table`.
#[must_use = "discarding the key iterator drops the computed keys"]
pub(crate) fn distinct_keys_for<P, I>(
    table: &WorkerTable<P, I>,
    column: ColumnNumber,
    room: &Rc<WorkerRoom>,
) -> DistinctKeys
where
    P: ColumnPool,
    I: Instruments,
{
    let Some(inner) = table.inner() else {
        return empty_distinct_keys();
    };
    let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
    match &inner.storage {
        TableStorage::Population(pop) if pop.pieces.len() == 1 => pop
            .pieces
            .first()
            .and_then(|piece| piece.columns.get(col_idx).map(|w| (w, piece.rows)))
            .map_or_else(empty_distinct_keys, |(words, rows)| {
                keys_from_packed_words(words, rows, room)
            }),
        TableStorage::Owned(owned) => {
            let mut buf = take_key_scratch(room);
            let row_len = usize::from(owned.rows);
            if let Some(col) = owned.columns.get(col_idx) {
                buf.extend_from_slice(col.get(..row_len).unwrap_or(col));
            }
            finalize_sorted_keys(buf, room)
        }
        TableStorage::Filled(filled) => {
            let mut buf = take_key_scratch(room);
            let row_len = usize::from(filled.rows);
            buf.reserve(row_len);
            for row in 0..row_len {
                buf.push(filled_cell_at(
                    filled,
                    column,
                    RowNumber::from(u32::try_from(row).unwrap_or(u32::MAX)),
                ));
            }
            finalize_sorted_keys(buf, room)
        }
        TableStorage::Population(pop) => {
            let mut buf = take_key_scratch(room);
            buf.reserve(usize::from(pop.rows));
            for piece in &pop.pieces {
                if let Some(words) = piece.columns.get(col_idx) {
                    words_service::append(words, piece.rows, &mut buf);
                }
            }
            finalize_sorted_keys(buf, room)
        }
    }
}

/// Returns an empty `DistinctKeys` iterator without allocating.
#[inline]
fn empty_distinct_keys() -> DistinctKeys {
    DistinctKeys::from_storage(DistinctKeysStorage::Inline {
        word: NULL_WORD,
        len: Count::from(0),
    })
}

/// Fast path for `DistinctKeys` over a single packed column (`Constant` / `Sequence` avoid sorting).
fn keys_from_packed_words(words: &Words, rows: RowCount, room: &Rc<WorkerRoom>) -> DistinctKeys {
    let row_len = usize::from(rows);
    if row_len == 0 {
        return empty_distinct_keys();
    }
    match words {
        Words::Constant(value) => DistinctKeys::from_storage(DistinctKeysStorage::Inline {
            word: *value,
            len: Count::from(1),
        }),
        Words::Sequence(base) => DistinctKeys::from_storage(DistinctKeysStorage::Sequence {
            base: *base,
            len: Count::from(row_len),
        }),
        Words::Byte(_, _) | Words::Short(_, _) | Words::Int(_, _) | Words::Full(_) => {
            let mut buf = take_key_scratch(room);
            buf.reserve(row_len);
            words_service::append(words, rows, &mut buf);
            finalize_sorted_keys(buf, room)
        }
    }
}

/// Sorts and deduplicates `buf`, wrapping it in shared `DistinctKeys` storage.
fn finalize_sorted_keys(mut buf: Vec<CellWord>, room: &Rc<WorkerRoom>) -> DistinctKeys {
    buf.sort_unstable();
    buf.dedup();
    let len = Count::from(buf.len());
    DistinctKeys::from_storage(DistinctKeysStorage::Shared(Rc::new(SharedKeyVec {
        words: RefCell::new(buf),
        len,
        room: Rc::clone(room),
    })))
}

impl Iterator for DistinctKeys {
    type Item = CellWord;

    fn next(&mut self) -> Option<Self::Item> {
        let index = usize::from(self.cursor());
        let word = match self.storage() {
            DistinctKeysStorage::Inline { word, len } => {
                (index < usize::from(*len)).then_some(*word)
            }
            DistinctKeysStorage::Sequence { base, len } => (index < usize::from(*len)).then(|| {
                let offset = u64::try_from(index).unwrap_or(u64::MAX);
                CellWord::from(u64::from(*base).wrapping_add(offset))
            }),
            DistinctKeysStorage::Shared(shared) => (index < usize::from(shared.len))
                .then(|| shared.words.borrow().get(index).copied())?,
        };
        if word.is_some() {
            self.advance();
        }
        word
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.len();
        (remaining, Some(remaining))
    }
}

impl ExactSizeIterator for DistinctKeys {
    fn len(&self) -> usize {
        let total = match self.storage() {
            DistinctKeysStorage::Inline { len, .. } | DistinctKeysStorage::Sequence { len, .. } => {
                usize::from(*len)
            }
            DistinctKeysStorage::Shared(shared) => usize::from(shared.len),
        };
        total.saturating_sub(usize::from(self.cursor()))
    }
}
