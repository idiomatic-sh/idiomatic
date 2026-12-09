//! Operations on `WorkerRoom` and `PieceBlock` postings via `RoomService`.

use super::types::{
    BoundEdge, DistinctScratch, EmptyPackEntry, PieceBlock, PieceBucket, PieceKey,
    PiecePostingBounds, Posting, WorkerRoom,
};
use crate::tables::concepts::packed_table::service::{
    intern_shape, renumber as renumber_block, shape_hash,
};
use crate::tables::concepts::packed_table::types::{HomeFile, PackedTable};
use crate::tables::concepts::packed_words::service as words_service;
use crate::tables::concepts::packed_words::types::Words;
use crate::tables::constants::{NULL_WORD, ROWS_IN, ROWS_OUT};
use crate::tables::types::StorePoint;
use instrumentation::{Instruments, MeasurementCount};
use ryo_table::table::service::columns;
use ryo_table::{
    CellWord, ColumnNumber, Count, FileRenumbering, MatchedRows, RowCount, RowHit, RowNumber,
    Shape, WordRenumbering,
};
use std::cell::{OnceCell, RefMut};
use std::rc::Rc;
use std::sync::Arc;

/// Maximum number of sorted key scratch vectors kept per worker room.
const MAX_KEY_SCRATCH: usize = 16;

/// Worker-room operations bound to one worker's shared room and measuring adapter.
#[derive(Debug)]
pub(crate) struct RoomService<I> {
    /// Worker-local shared scratch, schema interner, and piece postings.
    room: Rc<WorkerRoom>,
    /// Measuring adapter recording piece-posting builds.
    instruments: I,
}

impl<I> RoomService<I> {
    /// Constructs a worker-room service over `room` and `instruments`.
    #[must_use = "discarding the room service drops its worker room handle"]
    pub(crate) const fn new(room: Rc<WorkerRoom>, instruments: I) -> Self {
        Self { room, instruments }
    }

    /// Clones the shared worker room handle for RAII owners such as `SharedKeyVec`.
    #[must_use = "discarding the room handle drops scratch recycling"]
    pub(crate) fn share_room(&self) -> Rc<WorkerRoom> {
        Rc::clone(&self.room)
    }

    /// Borrows the reusable distinct scratch buffers mutably.
    pub(crate) fn borrow_distinct(&self) -> RefMut<'_, DistinctScratch> {
        self.room.distinct.borrow_mut()
    }

    /// Interns `shape` by content in the worker's schema interner.
    pub(crate) fn intern_shape(&self, shape: &Shape) -> Shape {
        intern_shape(&mut self.room.schemas.borrow_mut(), shape)
    }

    /// Remaps `packed` using the worker's schema interner.
    #[must_use = "discarding the renumbered block drops the coordinator mapping"]
    pub(crate) fn renumber(
        &self,
        packed: &PackedTable,
        files: FileRenumbering<'_>,
        words: WordRenumbering<'_>,
    ) -> PackedTable {
        renumber_block(packed, files, words, &mut self.room.schemas.borrow_mut())
    }

    /// Returns or creates the store's shared `PieceBlock` for `packed` so postings are reused across populations.
    pub(crate) fn piece_block(&self, packed: &PackedTable) -> Rc<PieceBlock> {
        let key = PieceKey {
            schema_hash: shape_hash(packed.shape()),
            home: packed.home(),
            rows: packed.row_count(),
        };
        let mut blocks = self.room.piece_blocks.borrow_mut();
        if let Some(bucket) = blocks.get(&key)
            && let Some(existing) = find_matching_block(bucket, packed)
        {
            return Rc::clone(existing);
        }
        let shape = self.intern_shape(packed.shape());
        let block = Rc::new(PieceBlock {
            shape,
            rows: packed.row_count(),
            home: packed.home(),
            columns: Arc::clone(packed.columns()),
            postings: OnceCell::new(),
            identity_rows: OnceCell::new(),
        });
        insert_piece_block(&mut blocks, key, Rc::clone(&block));
        block
    }

    /// Returns a canonical empty `PackedTable` for `shape`, sharing its backing across repeated empty packs.
    pub(crate) fn empty_packed(&self, shape: &Shape) -> PackedTable {
        let hash = shape_hash(shape);
        let mut cache = self.room.empty_packs.borrow_mut();
        let bucket = cache.entry(hash).or_default();
        if let Some(entry) = bucket.iter().find(|entry| entry.shape == *shape) {
            return entry_to_packed(entry);
        }
        let canonical = self.intern_shape(shape);
        let constant_null = Arc::new(Words::Constant(NULL_WORD));
        let entry = EmptyPackEntry {
            columns: core::iter::repeat_with(|| Arc::clone(&constant_null))
                .take(columns(&canonical).len())
                .collect(),
            shape: canonical,
        };
        let packed = entry_to_packed(&entry);
        bucket.push(entry);
        packed
    }

    /// Borrows a cleared key scratch vector from this worker's room for `DistinctKeys`.
    pub(crate) fn take_key_scratch(&self) -> Vec<CellWord> {
        let mut vector = self.room.key_scratch.borrow_mut().pop().unwrap_or_default();
        vector.clear();
        vector
    }

    /// Enters a store instrumentation point on this worker's measuring adapter.
    #[inline]
    pub(crate) fn enter(&self, point: StorePoint) -> I::Start
    where
        I: Instruments,
    {
        self.instruments.enter(point.into())
    }

    /// Emits standard `rows_in` / `rows_out` counts on leaving an instrumentation point.
    #[inline]
    pub(crate) fn leave_rows(&self, start: I::Start, rows_in: RowCount, rows_out: RowCount)
    where
        I: Instruments,
    {
        let count_in = u64::try_from(usize::from(rows_in)).unwrap_or(u64::MAX);
        let count_out = u64::try_from(usize::from(rows_out)).unwrap_or(u64::MAX);
        self.instruments.leave(
            start,
            &[
                MeasurementCount {
                    name: ROWS_IN,
                    value: count_in.into(),
                },
                MeasurementCount {
                    name: ROWS_OUT,
                    value: count_out.into(),
                },
            ],
        );
    }

    /// Finds rows matching `key` in `block`'s `column`, building and caching its posting on first probe.
    pub(crate) fn find_in_piece(
        &self,
        block: &PieceBlock,
        column: ColumnNumber,
        key: CellWord,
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
        match words.as_ref() {
            Words::Constant(value) if *value != key => return RowHit::Miss,
            Words::Constant(_) => {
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
                if let Some(delta) = u64::from(key).checked_sub(u64::from(*first))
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

        let Some(posting) = self.get_or_init_posting(block, column, words) else {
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
    pub(crate) fn rows_of_piece<'a>(
        &self,
        block: &'a PieceBlock,
        column: ColumnNumber,
        key: CellWord,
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
            Words::Constant(value) if *value == key => return MatchedRows(identity_rows(block)),
            Words::Constant(_) => return MatchedRows(&[]),
            Words::Sequence(first) => {
                if let Some(delta) = u64::from(key).checked_sub(u64::from(*first))
                    && let Ok(offset) = usize::try_from(delta)
                    && offset < row_len
                {
                    return MatchedRows(identity_rows(block).get(offset..=offset).unwrap_or(&[]));
                }
                return MatchedRows(&[]);
            }
            Words::Byte(_, _) | Words::Short(_, _) | Words::Int(_, _) | Words::Full(_) => {}
        }
        let Some(posting) = self.get_or_init_posting(block, column, words) else {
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

    /// Lazily initializes and borrows the posting for `column` without holding any `RefCell`.
    fn get_or_init_posting<'a>(
        &self,
        block: &'a PieceBlock,
        column: ColumnNumber,
        words: &Words,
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
        Some(slot.get_or_init(|| {
            let start = self
                .instruments
                .enter(StorePoint::PopulationPostings.into());
            let built = build_posting(words, block.rows);
            self.leave_rows(start, block.rows, block.rows);
            built
        }))
    }
}

impl<I: Instruments> Clone for RoomService<I> {
    fn clone(&self) -> Self {
        Self {
            room: Rc::clone(&self.room),
            instruments: self.instruments.clone(),
        }
    }
}

impl WorkerRoom {
    /// Returns a key scratch vector to this room when the final `DistinctKeys` handle drops.
    pub(crate) fn return_key_scratch(&self, mut vector: Vec<CellWord>) {
        if vector.capacity() == 0 {
            return;
        }
        vector.clear();
        let mut cache = self.key_scratch.borrow_mut();
        if cache.len() < MAX_KEY_SCRATCH {
            cache.push(vector);
        }
    }
}

/// Finds an already-cached `PieceBlock` for `packed` within `bucket`.
fn find_matching_block<'a>(
    bucket: &'a PieceBucket,
    packed: &PackedTable,
) -> Option<&'a Rc<PieceBlock>> {
    match bucket {
        PieceBucket::One(existing) => (Arc::ptr_eq(&existing.columns, packed.columns())
            && existing.rows == packed.row_count()
            && existing.home == packed.home()
            && existing.shape == *packed.shape())
        .then_some(existing),
        PieceBucket::Many(list) => list.iter().find(|existing| {
            Arc::ptr_eq(&existing.columns, packed.columns())
                && existing.rows == packed.row_count()
                && existing.home == packed.home()
                && existing.shape == *packed.shape()
        }),
    }
}

/// Inserts `block` into `blocks` under `key`, promoting `One` to `Many` only on bucket collision.
fn insert_piece_block(
    blocks: &mut rustc_hash::FxHashMap<PieceKey, PieceBucket>,
    key: PieceKey,
    block: Rc<PieceBlock>,
) {
    match blocks.remove(&key) {
        None => {
            let _previous = blocks.insert(key, PieceBucket::One(block));
        }
        Some(PieceBucket::One(existing)) => {
            let _previous = blocks.insert(key, PieceBucket::Many(vec![existing, block]));
        }
        Some(PieceBucket::Many(mut list)) => {
            list.push(block);
            let _previous = blocks.insert(key, PieceBucket::Many(list));
        }
    }
}

/// Materializes an empty `PackedTable` handle sharing an `EmptyPackEntry`'s canonical schema and columns.
fn entry_to_packed(entry: &EmptyPackEntry) -> PackedTable {
    PackedTable::from_parts(
        entry.shape.clone(),
        RowCount::from(0),
        HomeFile(0),
        Arc::clone(&entry.columns),
    )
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

/// Returns the first position at or after `lo_start` meeting `edge` for `key`.
fn bound_position(
    words: &Words,
    posting: &Posting,
    rows: RowCount,
    lo_start: Count,
    key: CellWord,
    edge: BoundEdge,
) -> Count {
    let (mut lo, mut hi) = (usize::from(lo_start), usize::from(rows));
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let word = words_service::at(words, posting_ordinal(posting, Count::from(mid), rows));
        let advance = match edge {
            BoundEdge::Lower => word < key,
            BoundEdge::Upper => word <= key,
        };
        if advance {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    Count::from(lo)
}

/// Binary-searches the half-open `[start, end)` range of `posting` entries matching `key`.
fn posting_bounds(
    words: &Words,
    posting: &Posting,
    rows: RowCount,
    key: CellWord,
) -> PiecePostingBounds {
    let start = bound_position(words, posting, rows, Count::from(0), key, BoundEdge::Lower);
    let end = bound_position(words, posting, rows, start, key, BoundEdge::Upper);
    PiecePostingBounds { start, end }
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
