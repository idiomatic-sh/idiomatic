//! Operations on worker room state and `PieceBlock` postings via `WorkerRoomService`.
use super::interface::WorkerRoomServicePort;
use super::types::{
    BoundEdge, DistinctScratch, EmptyPackEntry, KeyScratchEntries, PieceBlock, PiecePostingBounds,
    Posting, RoomId, RoomSpan, RoomStamp,
};
use crate::tables::concepts::packed_table::types::{
    HomeFile, PackedId, PackedTable, SchemaHash, SchemaInterner,
};
use crate::tables::concepts::packed_words::types::{
    OriginId, PackedCell, SequenceNumber, StoredWords, Words, WordsId,
};
use crate::tables::constants::NULL_WORD;
use crate::tables::types::{StoreCount, StorePoint};
use instrumentation::{Instruments, MeasurementCount};
use rustc_hash::FxHashMap;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::CellColumn;
use ryo_table::table::types::TableOrdinal;
use ryo_table::table::types::{CellWord, Count, MatchedRows, RowCount, RowNumber};
use std::cell::{Cell, OnceCell, RefCell, RefMut};
use std::rc::{Rc, Weak};
use std::sync::Arc;

/// Threshold above which dead weak `PieceBlock` entries are pruned before growing the cache map.
const PIECE_BLOCK_PRUNE_THRESHOLD: usize = 1024;

impl Default for RoomId {
    fn default() -> Self {
        Self(OriginId::default().0)
    }
}

/// Own the worker’s interned shapes, caches and scratch buffers.
pub(super) struct WorkerRoomService<I>
where
    I: Instruments,
{
    /// Unique 128-bit identity for this worker room.
    room_id: RoomId,
    /// Monotonic sequence counter minting stable packed, table, and population IDs within this room.
    next_id: Cell<SequenceNumber>,
    /// Weak cache of live `PieceBlock` instances keyed by stable `PackedId` so released populations
    /// drop their piece postings and column references immediately.
    piece_blocks: RefCell<FxHashMap<PackedId, Weak<PieceBlock>>>,
    /// Cached canonical empty `PackedTable` blocks keyed by content-hashed `Shape`.
    empty_packs: RefCell<FxHashMap<SchemaHash, Vec<EmptyPackEntry>>>,
    /// Content-hashed schema interner for transfer and receipt.
    schemas: RefCell<SchemaInterner>,
    /// Reusable scratch for `WorkerTablesServicePort::distinct`.
    distinct: RefCell<DistinctScratch>,
    /// Reusable sorted key scratch vectors returned when the last `DistinctKeys` clone drops.
    key_scratch: Rc<RefCell<KeyScratchEntries>>,
    /// Injected instruments.
    instruments: I,
}
impl<I> WorkerRoomService<I>
where
    I: Instruments,
{
    /// Retain this worker's configured inputs.
    pub(super) fn new(instruments: I) -> Self {
        Self {
            room_id: RoomId::default(),
            next_id: Cell::new(SequenceNumber::default()),
            piece_blocks: RefCell::new(FxHashMap::default()),
            empty_packs: RefCell::new(FxHashMap::default()),
            schemas: RefCell::new(SchemaInterner::default()),
            distinct: RefCell::new(DistinctScratch::default()),
            key_scratch: Rc::new(RefCell::new(KeyScratchEntries::default())),
            instruments,
        }
    }
    /// Build the postings for this piece only when the first lookup needs them.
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
            let start = RoomSpan(
                self.instruments
                    .enter(StorePoint::PopulationPostings.into()),
            );
            let built = build_posting(words, block.rows);
            self.leave_rows(start, block.rows, block.rows);
            built
        }))
    }
}
impl<I> WorkerRoomServicePort for WorkerRoomService<I>
where
    I: Instruments,
{
    type Start = RoomSpan<I>;
    /// Clones a handle to this worker room's reusable key scratch pool for `SharedKeyVec`.
    fn share_key_scratch(&self) -> Rc<RefCell<KeyScratchEntries>> {
        Rc::clone(&self.key_scratch)
    }

    /// Mints the next monotonic `RoomStamp` scoped to this worker room.
    fn next_stamp(&self) -> RoomStamp {
        let seq = self.next_id.get();
        self.next_id.set(SequenceNumber(seq.0.wrapping_add(1)));
        RoomStamp {
            room: self.room_id,
            seq,
        }
    }

    /// Mints the next monotonic `PackedId` scoped to this worker room.
    fn next_packed_id(&self) -> PackedId {
        let stamp = self.next_stamp();
        PackedId {
            origin: OriginId(stamp.room.0),
            seq: stamp.seq,
        }
    }

    /// Mints the next monotonic `WordsId` scoped to this worker room.
    fn next_words_id(&self) -> WordsId {
        let stamp = self.next_stamp();
        WordsId {
            origin: OriginId(stamp.room.0),
            seq: stamp.seq,
        }
    }

    /// Borrows the reusable distinct scratch buffers mutably.
    fn borrow_distinct(&self) -> RefMut<'_, DistinctScratch> {
        self.distinct.borrow_mut()
    }

    /// Interns `shape` by content in the worker's schema interner.
    fn intern_shape(&self, shape: &Shape) -> Shape {
        let mut interner = self.schemas.borrow_mut();
        let hash = SchemaHash::from(shape);
        let bucket = interner.buckets.entry(hash).or_default();
        if let Some(existing) = bucket.iter().find(|candidate| *candidate == shape) {
            return existing.clone();
        }
        let canonical = shape.clone();
        bucket.push(canonical.clone());
        canonical
    }

    /// Returns or creates the store's shared `PieceBlock` for `packed` so postings are reused across live populations.
    fn piece_block(&self, packed: &PackedTable) -> Rc<PieceBlock> {
        let packed_id = packed.id;
        let mut blocks = self.piece_blocks.borrow_mut();
        if let Some(existing) = blocks.get(&packed_id).and_then(Weak::upgrade) {
            debug_assert_eq!(
                &existing.shape, &packed.shape,
                "cached PieceBlock shape must match PackedTable with identical PackedId"
            );
            debug_assert_eq!(
                existing.rows, packed.rows,
                "cached PieceBlock rows must match PackedTable with identical PackedId"
            );
            debug_assert_eq!(
                existing.home, packed.home,
                "cached PieceBlock home must match PackedTable with identical PackedId"
            );
            return existing;
        }
        if blocks.len() >= PIECE_BLOCK_PRUNE_THRESHOLD && blocks.len() == blocks.capacity() {
            blocks.retain(|_id, weak| weak.strong_count() > 0);
        }
        let shape = self.intern_shape(&packed.shape);
        let block = Rc::new(PieceBlock {
            packed_id,
            shape,
            rows: packed.rows,
            home: packed.home,
            columns: Arc::clone(&packed.columns),
            postings: OnceCell::new(),
            identity_rows: OnceCell::new(),
        });
        let _previous = blocks.insert(packed_id, Rc::downgrade(&block));
        block
    }

    /// Returns a canonical empty `PackedTable` for `shape`, sharing its backing across repeated empty packs.
    fn empty_packed(&self, shape: &Shape) -> PackedTable {
        let hash = SchemaHash::from(shape);
        let mut cache = self.empty_packs.borrow_mut();
        let bucket = cache.entry(hash).or_default();
        if let Some(entry) = bucket.iter().find(|entry| entry.shape == *shape) {
            return entry_to_packed(entry);
        }
        let canonical = self.intern_shape(shape);
        let constant_null = Arc::new(StoredWords {
            id: self.next_words_id(),
            words: Words::Constant(NULL_WORD),
        });
        let entry = EmptyPackEntry {
            id: self.next_packed_id(),
            columns: core::iter::repeat_with(|| Arc::clone(&constant_null))
                .take(canonical.as_ref().len())
                .collect(),
            shape: canonical,
        };
        let packed = entry_to_packed(&entry);
        bucket.push(entry);
        packed
    }

    /// Borrows a cleared key scratch vector from this worker's room for `DistinctKeys`.
    fn take_key_scratch(&self) -> CellColumn {
        let mut vector = self.key_scratch.borrow_mut().0.pop().unwrap_or_default();
        vector.clear();
        CellColumn(vector)
    }
    /// Enters a store instrumentation point on this worker's measuring adapter.
    #[inline]
    #[track_caller]
    fn enter(&self, point: StorePoint) -> Self::Start {
        RoomSpan(self.instruments.enter(point.into()))
    }

    /// Report matched row count without charging a full input scan for an indexed lookup.
    #[inline]
    fn leave_matches(&self, start: Self::Start, matches: RowCount) {
        self.instruments.leave(
            start.0,
            &[MeasurementCount {
                name: StoreCount::RowsOut.into(),
                value: u64::try_from(usize::from(matches))
                    .unwrap_or(u64::MAX)
                    .into(),
            }],
        );
    }

    /// Emits standard `rows_in` / `rows_out` counts on leaving an instrumentation point.
    #[inline]
    fn leave_rows(&self, start: Self::Start, rows_in: RowCount, rows_out: RowCount) {
        let count_in = u64::try_from(usize::from(rows_in)).unwrap_or(u64::MAX);
        let count_out = u64::try_from(usize::from(rows_out)).unwrap_or(u64::MAX);
        self.instruments.leave(
            start.0,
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

    /// Stream matches without allocating an identity vector for constant or ordered encodings.
    fn find_in_piece<'a>(
        &'a self,
        block: &'a PieceBlock,
        column: ColumnNumber,
        key: CellWord,
    ) -> impl Iterator<Item = RowNumber> + 'a {
        let col = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        let len = usize::from(block.rows);
        let mut range = 0..0;
        let mut posting = None;
        if let Some(stored) = block.columns.get(col) {
            match &stored.words {
                Words::Constant(value) => {
                    if *value == key {
                        range = 0..len;
                    }
                }
                Words::Sequence(first) => {
                    if let Some(offset) = u64::from(key).checked_sub(u64::from(*first))
                        && let Ok(offset) = usize::try_from(offset)
                        && offset < len
                    {
                        range = offset..offset + 1;
                    }
                }
                words @ (Words::Byte(..) | Words::Short(..) | Words::Int(..) | Words::Full(_)) => {
                    if let Some(index) = self.get_or_init_posting(block, column, words) {
                        let bounds = posting_bounds(words, index, block.rows, key);
                        range = usize::from(bounds.start)..usize::from(bounds.end);
                        posting = Some(index);
                    }
                }
            }
        }
        range.filter_map(move |pos| match posting {
            None => match u32::try_from(pos) {
                Ok(value) => Some(RowNumber::from(value)),
                Err(_) => None,
            },
            Some(index) => Some(posting_ordinal(index, Count::from(pos), block.rows)),
        })
    }
    /// Returns a borrowed slice of row ordinals matching `key` in `block`'s `column`.
    fn rows_of_piece<'a>(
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
            .map(|row| RowNumber::from(TableOrdinal::from_index(row).0))
            .collect()
    })
}

/// Returns the row ordinal at `position` inside `posting`.
#[inline]
fn posting_ordinal(posting: &Posting, position: Count, rows: RowCount) -> RowNumber {
    let pos = usize::from(position);
    let row_len = usize::from(rows);
    match posting {
        Posting::Ordered => RowNumber::from(TableOrdinal::from_index(pos).0),
        Posting::Sorted(order) => order
            .get(pos)
            .copied()
            .unwrap_or_else(|| RowNumber::from(TableOrdinal::from_index(row_len).0)),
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
        let word = CellWord::from(PackedCell(
            words,
            posting_ordinal(posting, Count::from(mid), rows),
        ));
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
        let prev = RowNumber::from(TableOrdinal::from_index(row - 1).0);
        let curr = RowNumber::from(TableOrdinal::from_index(row).0);
        CellWord::from(PackedCell(words, prev)) <= CellWord::from(PackedCell(words, curr))
    });
    if ordered {
        return Posting::Ordered;
    }
    let mut order: Vec<RowNumber> = (0..row_len)
        .map(|row| RowNumber::from(TableOrdinal::from_index(row).0))
        .collect();
    order.sort_unstable_by_key(|&row| (CellWord::from(PackedCell(words, row)), row));
    Posting::Sorted(order.into_boxed_slice())
}
