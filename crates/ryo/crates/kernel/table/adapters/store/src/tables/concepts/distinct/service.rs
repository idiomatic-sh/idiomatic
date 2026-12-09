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

/// Deduplicates rows of `table` in input order, reusing `WorkerRoom::distinct` scratch.
/// Returns `table` unchanged when every row is already distinct.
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
    let (shape, rows, col_slices): (Shape, RowCount, Vec<Vec<CellWord>>) = match &inner.storage {
        TableStorage::Owned(owned) => {
            if usize::from(owned.rows) <= 1 {
                return table;
            }
            let kept = compute_distinct_rows(&owned.columns, owned.rows, room);
            if kept.len() == usize::from(owned.rows) {
                return table;
            }
            return build_distinct_output(
                &owned.shape,
                &owned.columns,
                &kept,
                pool,
                instruments,
                room,
            );
        }
        TableStorage::Filled(filled) => {
            if usize::from(filled.rows) <= 1 {
                return table;
            }
            let translated = materialize_filled(filled);
            (filled.shape.clone(), filled.rows, translated)
        }
        TableStorage::Population(pop) => {
            if usize::from(pop.rows) <= 1 {
                return table;
            }
            let full = materialize(pop, room, instruments);
            let kept = compute_distinct_rows(&full.columns, full.rows, room);
            if kept.len() == usize::from(full.rows) {
                return table;
            }
            return build_distinct_output(
                &pop.shape,
                &full.columns,
                &kept,
                pool,
                instruments,
                room,
            );
        }
    };
    let kept = compute_distinct_rows(&col_slices, rows, room);
    if kept.len() == usize::from(rows) {
        return table;
    }
    build_distinct_output(&shape, &col_slices, &kept, pool, instruments, room)
}

/// Computes distinct row ordinals in original source order using `room.distinct` scratch.
fn compute_distinct_rows(
    cols: &[Vec<CellWord>],
    rows: RowCount,
    room: &WorkerRoom,
) -> Vec<RowNumber> {
    let row_len = usize::from(rows);
    let mut scratch = room.distinct.borrow_mut();
    scratch.kept.clear();
    if cols.is_empty() {
        if row_len > 0 {
            scratch.kept.push(RowNumber::from(0));
        }
        return scratch.kept.clone();
    }
    if cols.len() == 1 {
        scratch.seen.clear();
        if let Some(first_col) = cols.first() {
            for (row, &word) in first_col.iter().take(row_len).enumerate() {
                if scratch.seen.insert(word) {
                    scratch
                        .kept
                        .push(RowNumber::from(u32::try_from(row).unwrap_or(u32::MAX)));
                }
            }
        }
        return scratch.kept.clone();
    }
    scratch.order.clear();
    scratch
        .order
        .extend((0..row_len).map(|row| RowNumber::from(u32::try_from(row).unwrap_or(u32::MAX))));
    scratch.order.sort_unstable_by(|&left_row, &right_row| {
        let idx_left = usize::try_from(u32::from(left_row)).unwrap_or(usize::MAX);
        let idx_right = usize::try_from(u32::from(right_row)).unwrap_or(usize::MAX);
        for col in cols {
            let left = col.get(idx_left).copied().unwrap_or(NULL_WORD);
            let right = col.get(idx_right).copied().unwrap_or(NULL_WORD);
            match left.cmp(&right) {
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
        let idx_row = usize::try_from(u32::from(row)).unwrap_or(usize::MAX);
        let same = prev.is_some_and(|prior| {
            let idx_prior = usize::try_from(u32::from(prior)).unwrap_or(usize::MAX);
            cols.iter()
                .all(|col| col.get(idx_prior).copied() == col.get(idx_row).copied())
        });
        if !same {
            scratch.kept.push(row);
            prev = Some(row);
        }
    }
    scratch.order = order;
    scratch.kept.sort_unstable();
    scratch.kept.clone()
}

/// Copies the kept distinct row ordinals into a pooled output `WorkerTable`.
fn build_distinct_output<P, I>(
    shape: &Shape,
    source_cols: &[Vec<CellWord>],
    kept: &[RowNumber],
    pool: &P,
    instruments: &I,
    room: &Rc<WorkerRoom>,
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
    for (src, dst) in source_cols.iter().zip(dst_cols.iter_mut()) {
        dst.extend(kept.iter().map(|&row| {
            let index = usize::try_from(u32::from(row)).unwrap_or(usize::MAX);
            src.get(index).copied().unwrap_or(NULL_WORD)
        }));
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

/// Materializes a `FilledInner` into run-namespace columns for multi-column distinct.
fn materialize_filled(filled: &FilledInner) -> Vec<Vec<CellWord>> {
    let declared = columns(&filled.shape);
    let row_len = usize::from(filled.rows);
    filled
        .columns
        .iter()
        .enumerate()
        .map(|(col_idx, col)| {
            let kind = declared
                .get(col_idx)
                .map_or(CellKind::Number, |decl| decl.kind);
            match kind {
                CellKind::Node => col
                    .iter()
                    .take(row_len)
                    .copied()
                    .map(translate_node)
                    .collect(),
                CellKind::Symbol => match filled.word_map.get() {
                    Some(map) => col
                        .iter()
                        .take(row_len)
                        .copied()
                        .map(|word| run_word(map, word))
                        .collect(),
                    None => col.iter().take(row_len).copied().collect(),
                },
                CellKind::File | CellKind::Span | CellKind::Number | CellKind::Flag => {
                    col.iter().take(row_len).copied().collect()
                }
            }
        })
        .collect()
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
        return DistinctKeys::from_storage(DistinctKeysStorage::Inline {
            word: NULL_WORD,
            len: Count::from(0),
        });
    };
    let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
    match &inner.storage {
        TableStorage::Population(pop) if pop.pieces.len() == 1 => {
            if let Some(piece) = pop.pieces.first()
                && let Some(words) = piece.columns.get(col_idx)
            {
                return keys_from_packed_words(words, piece.rows, room);
            }
            DistinctKeys::from_storage(DistinctKeysStorage::Inline {
                word: NULL_WORD,
                len: Count::from(0),
            })
        }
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
            if let Some(col) = filled.columns.get(col_idx) {
                let kind = columns(&filled.shape)
                    .get(col_idx)
                    .map_or(CellKind::Number, |decl| decl.kind);
                match kind {
                    CellKind::Node => {
                        buf.extend(col.iter().take(row_len).copied().map(translate_node));
                    }
                    CellKind::Symbol => match filled.word_map.get() {
                        Some(map) => {
                            buf.extend(
                                col.iter()
                                    .take(row_len)
                                    .copied()
                                    .map(|word| run_word(map, word)),
                            );
                        }
                        None => buf.extend_from_slice(col.get(..row_len).unwrap_or(col)),
                    },
                    CellKind::File | CellKind::Span | CellKind::Number | CellKind::Flag => {
                        buf.extend_from_slice(col.get(..row_len).unwrap_or(col));
                    }
                }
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

/// Fast path for `DistinctKeys` over a single packed column (`Constant` / `Sequence` avoid sorting).
fn keys_from_packed_words(words: &Words, rows: RowCount, room: &Rc<WorkerRoom>) -> DistinctKeys {
    let row_len = usize::from(rows);
    if row_len == 0 {
        return DistinctKeys::from_storage(DistinctKeysStorage::Inline {
            word: NULL_WORD,
            len: Count::from(0),
        });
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
