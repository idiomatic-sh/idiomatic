//! Operations on `WorkerRoom` and `PieceBlock` postings via `RoomService`.

use super::types::{
    BoundEdge, DistinctScratch, EmptyPackEntry, PieceBlock, PiecePostingBounds, Posting, RoomId,
    RoomStamp, WorkerRoom,
};
use crate::tables::concepts::packed_table::service::{
    intern_shape, renumber as renumber_block, shape_hash,
};
use crate::tables::concepts::packed_table::types::{HomeFile, PackedId, PackedTable};
use crate::tables::concepts::packed_words::service::{self as words_service, random_origin_id};
use crate::tables::concepts::packed_words::types::{
    OriginId, SequenceNumber, StoredWords, Words, WordsId,
};
use crate::tables::constants::{
    MAX_DISTINCT_SCRATCH_CAP, MAX_INDEX_SPARE_ROWS, MAX_KEY_SCRATCH, MAX_KEY_SCRATCH_CAP,
    MAX_SPARE_COLUMN_CAP, MIN_DISTINCT_SCRATCH_CAP, MIN_INDEX_SPARE_ROWS, MIN_KEY_SCRATCH,
    MIN_KEY_SCRATCH_CAP, MIN_SPARE_COLUMN_CAP, NULL_WORD,
};
use crate::tables::types::{StoreCount, StorePoint};
use instrumentation::{Instruments, MeasurementCount};
use ryo_table::table::service::columns;
use ryo_table::{
    CellWord, ColumnNumber, Count, FileRenumbering, MatchedRows, RowCount, RowHit, RowNumber,
    Shape, WordRenumbering, WorkerShare,
};
use std::cell::{OnceCell, RefMut};
use std::rc::Rc;
use std::sync::Arc;

/// Threshold above which dead weak `PieceBlock` entries are pruned before growing the cache map.
const PIECE_BLOCK_PRUNE_THRESHOLD: usize = 1024;

impl Default for RoomId {
    fn default() -> Self {
        Self(random_origin_id().0)
    }
}

impl Default for WorkerRoom {
    fn default() -> Self {
        Self {
            room_id: RoomId::default(),
            share: WorkerShare(Count::from(1)),
            next_id: std::cell::Cell::default(),
            index_spare: std::cell::RefCell::default(),
            piece_blocks: std::cell::RefCell::default(),
            empty_packs: std::cell::RefCell::default(),
            schemas: std::cell::RefCell::default(),
            distinct: std::cell::RefCell::default(),
            key_scratch: std::cell::RefCell::default(),
        }
    }
}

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

    /// Mints the next monotonic `RoomStamp` scoped to this worker room.
    pub(crate) fn next_stamp(&self) -> RoomStamp {
        let seq = self.room.next_id.get();
        self.room.next_id.set(SequenceNumber(seq.0.wrapping_add(1)));
        RoomStamp {
            room: self.room.room_id,
            seq,
        }
    }

    /// Mints the next monotonic `PackedId` scoped to this worker room.
    pub(crate) fn next_packed_id(&self) -> PackedId {
        let stamp = self.next_stamp();
        PackedId {
            origin: OriginId(stamp.room.0),
            seq: stamp.seq,
        }
    }

    /// Mints the next monotonic `WordsId` scoped to this worker room.
    pub(crate) fn next_words_id(&self) -> WordsId {
        let stamp = self.next_stamp();
        WordsId {
            origin: OriginId(stamp.room.0),
            seq: stamp.seq,
        }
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

    /// Returns or creates the store's shared `PieceBlock` for `packed` so postings are reused across live populations.
    pub(crate) fn piece_block(&self, packed: &PackedTable) -> Rc<PieceBlock> {
        let packed_id = packed.id();
        let mut blocks = self.room.piece_blocks.borrow_mut();
        if let Some(existing) = blocks.get(&packed_id).and_then(std::rc::Weak::upgrade) {
            debug_assert_eq!(
                &existing.shape,
                packed.shape(),
                "cached PieceBlock shape must match PackedTable with identical PackedId"
            );
            debug_assert_eq!(
                existing.rows,
                packed.row_count(),
                "cached PieceBlock rows must match PackedTable with identical PackedId"
            );
            debug_assert_eq!(
                existing.home,
                packed.home(),
                "cached PieceBlock home must match PackedTable with identical PackedId"
            );
            return existing;
        }
        if blocks.len() >= PIECE_BLOCK_PRUNE_THRESHOLD && blocks.len() == blocks.capacity() {
            blocks.retain(|_id, weak| weak.strong_count() > 0);
        }
        let shape = self.intern_shape(packed.shape());
        let block = Rc::new(PieceBlock {
            packed_id,
            shape,
            rows: packed.row_count(),
            home: packed.home(),
            columns: Arc::clone(packed.columns()),
            postings: OnceCell::new(),
            identity_rows: OnceCell::new(),
        });
        let _previous = blocks.insert(packed_id, Rc::downgrade(&block));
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
        let constant_null = Arc::new(StoredWords::new(
            self.next_words_id(),
            Words::Constant(NULL_WORD),
        ));
        let entry = EmptyPackEntry {
            id: self.next_packed_id(),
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

    /// Returns the share-scaled retained capacity ceiling for `DistinctScratch` buffers.
    pub(crate) fn max_distinct_scratch_cap(&self) -> Count {
        self.room.max_distinct_scratch_cap()
    }

    /// Returns the share-scaled retained capacity ceiling for returned fill columns.
    pub(crate) fn max_fill_spare_cap(&self) -> Count {
        self.room.max_fill_spare_cap()
    }
}

impl<I: Instruments> RoomService<I> {
    /// Enters a store instrumentation point on this worker's measuring adapter.
    #[inline]
    pub(crate) fn enter(&self, point: StorePoint) -> I::Start {
        self.instruments.enter(point.into())
    }

    /// Emits standard `rows_in` / `rows_out` counts on leaving an instrumentation point.
    #[inline]
    pub(crate) fn leave_rows(&self, start: I::Start, rows_in: RowCount, rows_out: RowCount) {
        let count_in = u64::try_from(usize::from(rows_in)).unwrap_or(u64::MAX);
        let count_out = u64::try_from(usize::from(rows_out)).unwrap_or(u64::MAX);
        self.instruments.leave(
            start,
            &[
                MeasurementCount {
                    name: StoreCount::RowsIn.into(),
                    value: count_in.into(),
                },
                MeasurementCount {
                    name: StoreCount::RowsOut.into(),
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
    ) -> RowHit {
        let col = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        let Some(stored) = block.columns.get(col) else {
            return RowHit::Miss;
        };
        let words = &stored.words;
        let row_len = usize::from(block.rows);
        match words {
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
    ) -> MatchedRows<'a> {
        let col = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        let Some(stored) = block.columns.get(col) else {
            return MatchedRows(&[]);
        };
        let words = &stored.words;
        let row_len = usize::from(block.rows);
        if row_len == 0 {
            return MatchedRows(&[]);
        }
        match words {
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
    ) -> Option<&'a Posting> {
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

impl WorkerRoom {
    /// Creates a worker room whose retained scratch caps scale inversely with `share`.
    #[must_use = "discarding the worker room drops its scratch state"]
    pub(crate) fn with_share(share: WorkerShare) -> Self {
        Self {
            share,
            ..Self::default()
        }
    }

    /// Active worker concurrency count clamped to at least one.
    fn workers(&self) -> Count {
        Count::from(usize::from(self.share.0).max(1))
    }

    /// Share-scaled maximum number of recycled key scratch vectors retained in this room.
    pub(crate) fn max_key_scratch(&self) -> Count {
        Count::from((MAX_KEY_SCRATCH / usize::from(self.workers())).max(MIN_KEY_SCRATCH))
    }

    /// Share-scaled maximum retained capacity of one recycled key scratch vector.
    pub(crate) fn max_key_scratch_cap(&self) -> Count {
        Count::from((MAX_KEY_SCRATCH_CAP / usize::from(self.workers())).max(MIN_KEY_SCRATCH_CAP))
    }

    /// Share-scaled maximum retained capacity for `DistinctScratch` buffers.
    pub(crate) fn max_distinct_scratch_cap(&self) -> Count {
        Count::from(
            (MAX_DISTINCT_SCRATCH_CAP / usize::from(self.workers())).max(MIN_DISTINCT_SCRATCH_CAP),
        )
    }

    /// Share-scaled maximum table row count allowed to reuse `index_spare`.
    pub(crate) fn max_index_spare_rows(&self) -> Count {
        Count::from((MAX_INDEX_SPARE_ROWS / usize::from(self.workers())).max(MIN_INDEX_SPARE_ROWS))
    }

    /// Share-scaled maximum capacity retained when returning fill columns to the pool.
    pub(crate) fn max_fill_spare_cap(&self) -> Count {
        Count::from((MAX_SPARE_COLUMN_CAP / usize::from(self.workers())).max(MIN_SPARE_COLUMN_CAP))
    }

    /// Returns a key scratch vector to this room when the final `DistinctKeys` handle drops,
    /// discarding oversized outlier buffers so heavy queries do not pin multi-megabyte scratch.
    pub(crate) fn return_key_scratch(&self, mut vector: Vec<CellWord>) {
        let max_cap = usize::from(self.max_key_scratch_cap());
        if vector.capacity() == 0 || vector.capacity() > max_cap {
            return;
        }
        vector.clear();
        let mut cache = self.key_scratch.borrow_mut();
        if cache.len() < usize::from(self.max_key_scratch()) {
            cache.push(vector);
        }
    }
}

/// Materializes an empty `PackedTable` handle sharing an `EmptyPackEntry`'s canonical schema, ID, and columns.
fn entry_to_packed(entry: &EmptyPackEntry) -> PackedTable {
    PackedTable::from_parts_with_id(
        entry.id,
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
