//! Operations on `WorkerRoom` and `PieceBlock` postings.

use super::types::{
    BlockAddr, EmptyPackEntry, PieceBlock, PiecePostingBounds, Posting, WorkerRoom,
};
use crate::tables::concepts::packed_table::service::{intern_shape, shape_hash};
use crate::tables::concepts::packed_table::types::{HomeFile, PackedTable};
use crate::tables::concepts::packed_words::service as words_service;
use crate::tables::concepts::packed_words::types::Words;
use crate::tables::constants::{NULL_WORD, ROWS_IN, ROWS_OUT};
use crate::tables::types::StorePoint;
use instrumentation::{Instruments, MeasurementCount};
use ryo_table::table::service::columns;
use ryo_table::{CellWord, ColumnNumber, Count, MatchedRows, RowCount, RowHit, RowNumber, Shape};
use std::cell::OnceCell;
use std::rc::Rc;
use std::sync::Arc;

/// Maximum number of sorted key scratch vectors kept per worker room.
const MAX_KEY_SCRATCH: usize = 16;

/// Materializes an empty `PackedTable` handle sharing an `EmptyPackEntry`'s canonical schema and columns.
fn entry_to_packed(entry: &EmptyPackEntry) -> PackedTable {
    PackedTable::from_parts(
        entry.shape.clone(),
        RowCount::from(0),
        HomeFile(0),
        Arc::clone(&entry.columns),
    )
}

/// Returns or creates the store's shared `PieceBlock` for `packed` so postings are reused across populations.
pub(crate) fn piece_block(room: &WorkerRoom, packed: &PackedTable) -> Rc<PieceBlock> {
    let key = BlockAddr(Arc::as_ptr(packed.columns()).cast::<()>().addr());
    let mut blocks = room.piece_blocks.borrow_mut();
    if let Some(existing) = blocks.get(&key)
        && Arc::ptr_eq(&existing.columns, packed.columns())
        && existing.rows == packed.row_count()
        && existing.home == packed.home()
        && existing.shape == *packed.shape()
    {
        return Rc::clone(existing);
    }
    let shape = intern_shape(&mut room.schemas.borrow_mut(), packed.shape());
    let block = Rc::new(PieceBlock {
        shape,
        rows: packed.row_count(),
        home: packed.home(),
        columns: Arc::clone(packed.columns()),
        postings: OnceCell::new(),
        identity_rows: OnceCell::new(),
    });
    let _previous = blocks.insert(key, Rc::clone(&block));
    block
}

/// Returns a canonical empty `PackedTable` for `shape`, sharing its backing across repeated empty packs.
pub(crate) fn empty_packed(room: &WorkerRoom, shape: &Shape) -> PackedTable {
    let hash = shape_hash(shape);
    let mut cache = room.empty_packs.borrow_mut();
    let bucket = cache.entry(hash).or_default();
    if let Some(entry) = bucket.iter().find(|entry| entry.shape == *shape) {
        return entry_to_packed(entry);
    }
    let canonical = intern_shape(&mut room.schemas.borrow_mut(), shape);
    let width = columns(&canonical).len();
    let constant_null = Arc::new(Words::Constant(NULL_WORD));
    let packed_columns: Arc<[Arc<Words>]> = core::iter::repeat_with(|| Arc::clone(&constant_null))
        .take(width)
        .collect();
    let entry = EmptyPackEntry {
        shape: canonical,
        columns: packed_columns,
    };
    let packed = entry_to_packed(&entry);
    bucket.push(entry);
    packed
}

/// Finds rows matching `key` in `block`'s `column`, building and caching its posting on first probe.
pub(crate) fn find_in_piece<I>(
    block: &PieceBlock,
    column: ColumnNumber,
    key: CellWord,
    instruments: &I,
    mut hit: impl FnMut(RowNumber) -> RowHit,
) -> RowHit
where
    I: Instruments,
{
    let col = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
    let Some(words) = block.columns.get(col) else {
        return RowHit::Miss;
    };
    let row_len = usize::from(block.rows);
    let raw_key = u64::from(key);
    match words.as_ref() {
        Words::Constant(value) => {
            if *value != key {
                return RowHit::Miss;
            }
            for row in 0..row_len {
                if let Ok(ordinal) = u32::try_from(row)
                    && hit(RowNumber::from(ordinal)) == RowHit::Hit
                {
                    return RowHit::Hit;
                }
            }
            return RowHit::Miss;
        }
        Words::Sequence(first) => {
            if let Some(delta) = raw_key.checked_sub(u64::from(*first))
                && let Ok(offset) = usize::try_from(delta)
                && offset < row_len
                && let Ok(ordinal) = u32::try_from(offset)
            {
                return hit(RowNumber::from(ordinal));
            }
            return RowHit::Miss;
        }
        Words::Byte(_, _) | Words::Short(_, _) | Words::Int(_, _) | Words::Full(_) => {}
    }

    let Some(posting) = get_or_init_posting(block, column, words, instruments) else {
        return RowHit::Miss;
    };
    let range = posting_bounds(words, posting, block.rows, key);
    for pos in usize::from(range.start)..usize::from(range.end) {
        let row = posting_ordinal(posting, Count::from(pos), block.rows);
        if hit(row) == RowHit::Hit {
            return RowHit::Hit;
        }
    }
    RowHit::Miss
}

/// Returns a borrowed slice of row ordinals matching `key` in `block`'s `column`.
#[must_use = "discarding the matched rows drops the piece lookup result"]
pub(crate) fn rows_of_piece<'a, I>(
    block: &'a PieceBlock,
    column: ColumnNumber,
    key: CellWord,
    instruments: &I,
) -> MatchedRows<'a>
where
    I: Instruments,
{
    let col = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
    let Some(words) = block.columns.get(col) else {
        return MatchedRows(&[]);
    };
    let row_len = usize::from(block.rows);
    if row_len == 0 {
        return MatchedRows(&[]);
    }
    match words.as_ref() {
        Words::Constant(value) => {
            if *value == key {
                MatchedRows(identity_rows(block))
            } else {
                MatchedRows(&[])
            }
        }
        Words::Sequence(first) => {
            if let Some(delta) = u64::from(key).checked_sub(u64::from(*first))
                && let Ok(offset) = usize::try_from(delta)
                && offset < row_len
            {
                return MatchedRows(identity_rows(block).get(offset..=offset).unwrap_or(&[]));
            }
            MatchedRows(&[])
        }
        Words::Byte(_, _) | Words::Short(_, _) | Words::Int(_, _) | Words::Full(_) => {
            let Some(posting) = get_or_init_posting(block, column, words, instruments) else {
                return MatchedRows(&[]);
            };
            let range = posting_bounds(words, posting, block.rows, key);
            let (lo, hi) = (usize::from(range.start), usize::from(range.end));
            if lo >= hi {
                return MatchedRows(&[]);
            }
            match posting {
                Posting::Ordered => MatchedRows(identity_rows(block).get(lo..hi).unwrap_or(&[])),
                Posting::Sorted(order) => MatchedRows(order.get(lo..hi).unwrap_or(&[])),
            }
        }
    }
}

/// Lazily initializes and borrows the posting for `column` without holding any `RefCell`.
fn get_or_init_posting<'a, I>(
    block: &'a PieceBlock,
    column: ColumnNumber,
    words: &Words,
    instruments: &I,
) -> Option<&'a Posting>
where
    I: Instruments,
{
    let col = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
    let slots = block.postings.get_or_init(|| {
        core::iter::repeat_with(OnceCell::new)
            .take(block.columns.len())
            .collect()
    });
    let slot = slots.get(col)?;
    let row_len = usize::from(block.rows);
    Some(slot.get_or_init(|| {
        let start = instruments.enter(StorePoint::PopulationPostings.into());
        let built = build_posting(words, block.rows);
        instruments.leave(
            start,
            &[
                MeasurementCount {
                    name: ROWS_IN,
                    value: u64::try_from(row_len).unwrap_or(u64::MAX).into(),
                },
                MeasurementCount {
                    name: ROWS_OUT,
                    value: u64::try_from(row_len).unwrap_or(u64::MAX).into(),
                },
            ],
        );
        built
    }))
}

/// Returns lazily initialized identity row ordinals `0..block.rows` for `rows_of_piece`.
fn identity_rows(block: &PieceBlock) -> &[RowNumber] {
    block.identity_rows.get_or_init(|| {
        (0..usize::from(block.rows))
            .map(|row| RowNumber::from(u32::try_from(row).unwrap_or(u32::MAX)))
            .collect()
    })
}

/// Returns the row ordinal at `position` inside `posting`.
#[inline]
fn posting_ordinal(posting: &Posting, position: Count, rows: RowCount) -> RowNumber {
    let pos = usize::from(position);
    let row_len = usize::from(rows);
    match posting {
        Posting::Ordered => RowNumber::from(u32::try_from(pos).unwrap_or(u32::MAX)),
        Posting::Sorted(order) => order
            .get(pos)
            .copied()
            .unwrap_or_else(|| RowNumber::from(u32::try_from(row_len).unwrap_or(u32::MAX))),
    }
}

/// Binary-searches the half-open `[start, end)` range of `posting` entries matching `key`.
fn posting_bounds(
    words: &Words,
    posting: &Posting,
    rows: RowCount,
    key: CellWord,
) -> PiecePostingBounds {
    let row_len = usize::from(rows);
    let (mut lo, mut hi) = (0_usize, row_len);
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let row = posting_ordinal(posting, Count::from(mid), rows);
        if words_service::at(words, row) < key {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    let start = lo;
    let (mut end_lo, mut end_hi) = (start, row_len);
    while end_lo < end_hi {
        let mid = end_lo + (end_hi - end_lo) / 2;
        let row = posting_ordinal(posting, Count::from(mid), rows);
        if words_service::at(words, row) <= key {
            end_lo = mid + 1;
        } else {
            end_hi = mid;
        }
    }
    PiecePostingBounds {
        start: Count::from(start),
        end: Count::from(end_lo),
    }
}

/// Builds a posting for one packed column (detecting already-ordered columns without allocating).
fn build_posting(words: &Words, rows: RowCount) -> Posting {
    let row_len = usize::from(rows);
    let ordered = (1..row_len).all(|row| {
        let prev = RowNumber::from(u32::try_from(row - 1).unwrap_or(u32::MAX));
        let curr = RowNumber::from(u32::try_from(row).unwrap_or(u32::MAX));
        words_service::at(words, prev) <= words_service::at(words, curr)
    });
    if ordered {
        return Posting::Ordered;
    }
    let mut order: Vec<RowNumber> = (0..row_len)
        .map(|row| RowNumber::from(u32::try_from(row).unwrap_or(u32::MAX)))
        .collect();
    order.sort_unstable_by_key(|&row| (words_service::at(words, row), row));
    Posting::Sorted(order.into_boxed_slice())
}

/// Borrows a cleared key scratch vector from `room` for `DistinctKeys`.
pub(crate) fn take_key_scratch(room: &WorkerRoom) -> Vec<CellWord> {
    let mut vector = room.key_scratch.borrow_mut().pop().unwrap_or_default();
    vector.clear();
    vector
}

/// Returns a key scratch vector to `room` when the final `DistinctKeys` handle drops.
pub(crate) fn return_key_scratch(room: &WorkerRoom, mut vector: Vec<CellWord>) {
    if vector.capacity() == 0 {
        return;
    }
    vector.clear();
    let mut cache = room.key_scratch.borrow_mut();
    if cache.len() < MAX_KEY_SCRATCH {
        cache.push(vector);
    }
}
