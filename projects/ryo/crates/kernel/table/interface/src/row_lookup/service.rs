//! Compressed, ordered postings for one or several indexed words.

use super::constants::{
    IX_CELLS, KEY_MULTIPLIER, MAP_CAPACITY, MAP_COUNT, OFFSET_DENSE_FACTOR, OFFSET_DENSE_MAX_SPAN,
    OFFSET_DENSE_MIN, REUSE_MIN_CAP, SCRATCH_CAPACITY, SOURCE_ORDINALS, ZERO_DENSE_FACTOR,
    ZERO_DENSE_MAX_SPAN, ZERO_DENSE_MIN,
};
use super::interface::{FilePostingsServicePort, RowLookupServicePort};
use super::types::{
    ColumnIndex, IndexCounter, IndexKey, IndexSpare, NullBucket, PostingRange, PostingStorage,
    TablePoint,
};
use crate::table::types::{CellWord, Count, Half, MatchedRows, RowNumber};
use core::fmt::{Debug, Formatter, Result as FmtResult};
use instrumentation::{CountName, Instruments, MeasurementCount, PointName};
use rustc_hash::FxHashMap;
use std::borrow::Borrow;
use std::iter::Zip;

impl From<TablePoint> for PointName {
    fn from(point: TablePoint) -> Self {
        let name: &'static str = point.into();
        name.into()
    }
}

impl From<IndexCounter> for CountName {
    fn from(counter: IndexCounter) -> Self {
        let name: &'static str = counter.into();
        name.into()
    }
}

/// Builds worker-local postings with the instruments selected at composition.
#[derive(Clone, Debug)]
pub(super) struct RowLookupService<I, Storage = IndexSpare> {
    /// The worker's measurement capability.
    instruments: I,
    /// Reusable worker storage.
    spare: Storage,
}

impl<I: Instruments> RowLookupService<I> {
    /// Injects the worker's instruments once for subsequent builds.
    pub(super) fn new(instruments: I, spare: IndexSpare) -> Self {
        Self { instruments, spare }
    }
}

impl<I: Instruments> Borrow<I> for RowLookupService<I> {
    fn borrow(&self) -> &I {
        &self.instruments
    }
}

impl<'a, I: Instruments, W: RowLookupServicePort + Borrow<I>> From<(&'a W, &'a mut IndexSpare)>
    for RowLookupService<&'a I, &'a mut IndexSpare>
{
    fn from((worker, buffers): (&'a W, &'a mut IndexSpare)) -> Self {
        Self {
            instruments: worker.borrow(),
            spare: buffers,
        }
    }
}

impl<I: Instruments> FilePostingsServicePort for RowLookupService<&I, &mut IndexSpare> {
    fn build(&mut self, keys: impl ExactSizeIterator<Item = IndexKey>) -> ColumnIndex {
        let mut spare = SparePool(self.spare);
        let PostingInput { buffer, input_rows } = spare.prepare_keys(keys);
        let start = self.instruments.enter(TablePoint::BuildIndex.into());
        let index = match choose_posting_plan(&buffer, input_rows) {
            PostingPlan::Empty => empty_column_index(),
            PostingPlan::Dense(layout) => spare.build_dense(&buffer, layout),
            PostingPlan::Sparse => spare.build_sparse(&buffer),
        };
        spare.return_scratch(buffer);
        self.instruments.leave(
            start,
            &[
                MeasurementCount {
                    name: IndexCounter::InputKeys.into(),
                    value: u64::from(u32::from(input_rows)).into(),
                },
                MeasurementCount {
                    name: IndexCounter::Postings.into(),
                    value: u64::from(u32::from(posting_count(index.0.rows.len().into()))).into(),
                },
            ],
        );
        index
    }

    fn give_back(&mut self, index: ColumnIndex) -> Count {
        SparePool(self.spare).recycle(index)
    }
}

impl<I: Instruments> RowLookupServicePort for RowLookupService<I> {
    type File<'a>
        = RowLookupService<&'a I, &'a mut IndexSpare>
    where
        Self: 'a;

    fn build(&mut self, keys: impl ExactSizeIterator<Item = IndexKey>) -> ColumnIndex {
        let mut spare = SparePool(&mut self.spare);
        let PostingInput { buffer, input_rows } = spare.prepare_keys(keys);
        let start = self.instruments.enter(TablePoint::BuildIndex.into());
        let index = match choose_posting_plan(&buffer, input_rows) {
            PostingPlan::Empty => empty_column_index(),
            PostingPlan::Dense(layout) => spare.build_dense(&buffer, layout),
            PostingPlan::Sparse => spare.build_sparse(&buffer),
        };
        spare.return_scratch(buffer);
        self.instruments.leave(
            start,
            &[
                MeasurementCount {
                    name: IndexCounter::InputKeys.into(),
                    value: u64::from(u32::from(input_rows)).into(),
                },
                MeasurementCount {
                    name: IndexCounter::Postings.into(),
                    value: u64::from(u32::from(posting_count(index.0.rows.len().into()))).into(),
                },
            ],
        );
        index
    }
    fn get<'a>(&self, index: &'a ColumnIndex, key: IndexKey) -> MatchedRows<'a> {
        let index = &index.0;
        let range = if index.offsets.is_empty() {
            let Some(posting) = index.spans.get(&key) else {
                return MatchedRows(&[]);
            };
            let start = u32::from(posting.start);
            start..start + u32::from(posting.length)
        } else {
            let raw = u64::from(key);
            let present = usize::from(index.present_buckets);
            let delta = raw.wrapping_sub(u64::from(index.base));
            let slot = if delta < u64::try_from(present).unwrap_or(0) {
                usize::try_from(delta).unwrap_or(usize::MAX)
            } else if index.null_bucket == NullBucket::Present && raw == u64::MAX {
                present
            } else {
                return MatchedRows(&[]);
            };
            let Some(&[start, end]) = index
                .offsets
                .get(slot..)
                .and_then(|tail| tail.first_chunk::<2>())
            else {
                return MatchedRows(&[]);
            };
            u32::from(start)..u32::from(end)
        };
        let matched = match index.rows.get(
            usize::try_from(range.start).unwrap_or(usize::MAX)
                ..usize::try_from(range.end).unwrap_or(usize::MAX),
        ) {
            Some(slice) => slice,
            None => &[],
        };
        MatchedRows(matched)
    }

    /// Returns the index's storage to the worker's bounded spare.
    fn give_back(&mut self, index: ColumnIndex) -> Count {
        SparePool(&mut self.spare).recycle(index)
    }

    /// Returns a single word unchanged, or combines several words in column order.
    fn key_of(&self, mut cells: impl Iterator<Item = CellWord>) -> IndexKey {
        let Some(first) = cells.next().map(u64::from) else {
            return IndexKey::from(0);
        };
        let Some(second) = cells.next() else {
            return IndexKey::from(first);
        };
        let combine = |hash: IndexKey, cell: CellWord| {
            let hash = u64::from(hash);
            IndexKey::from((hash.rotate_left(5) ^ u64::from(cell)).wrapping_mul(KEY_MULTIPLIER))
        };
        let hash = combine(IndexKey::from(first.wrapping_mul(KEY_MULTIPLIER)), second);
        cells.fold(hash, combine)
    }
}

/// Prepared keys with a validated posting count.
struct PostingInput {
    /// Collected before measurement.
    buffer: Vec<IndexKey>,
    /// Number of rows representable by posting offsets.
    input_rows: Half,
}

/// Reject oversized input before borrowing worker scratch. Every count also fits a measurement.
fn posting_count(rows: Count) -> Half {
    let size = usize::from(rows);
    let [first, second, third, fourth, ..] = size.to_le_bytes();
    let count = u32::from_le_bytes([first, second, third, fourth]);
    assert_eq!(
        usize::from(Half::from(count)),
        size,
        "posting offsets exceed the row number range"
    );
    Half::from(count)
}

/// Layout parameters for a dense offset-based CSR postings index.
#[derive(Clone, Copy)]
struct DenseLayout {
    /// Minimum key mapped to bucket `0`.
    base: IndexKey,
    /// Number of offset entries (`present_buckets + null_extra + 1`).
    slots: Count,
    /// Whether `u64::MAX` is routed to a trailing sentinel bucket.
    null_bucket: NullBucket,
}

/// Chosen postings layout for one input key slice.
#[derive(Clone, Copy)]
enum PostingPlan {
    /// No input keys.
    Empty,
    /// Dense offset-based CSR postings.
    Dense(DenseLayout),
    /// Sparse hash-chained postings.
    Sparse,
}

/// Build an empty postings index with zero allocations.
fn empty_column_index() -> ColumnIndex {
    ColumnIndex(PostingStorage {
        base: IndexKey::from(0),
        present_buckets: Count::from(0),
        null_bucket: NullBucket::Absent,
        offsets: Vec::new(),
        spans: FxHashMap::default(),
        rows: Vec::new(),
    })
}

/// Selects the dense CSR or sparse hash postings representation for the input words.
fn choose_posting_plan(keys: &[IndexKey], input_rows: Half) -> PostingPlan {
    if keys.is_empty() {
        return PostingPlan::Empty;
    }
    let mut lo = u64::MAX;
    let mut hi = 0_u64;
    for &key in keys {
        let raw = u64::from(key);
        lo = lo.min(raw);
        hi = hi.max(raw);
    }
    let (min_present, max_present, has_null) = if hi == u64::MAX {
        let mut min_p = u64::MAX;
        let mut max_p = 0_u64;
        for &key in keys {
            let raw = u64::from(key);
            if raw != u64::MAX {
                min_p = min_p.min(raw);
                max_p = max_p.max(raw);
            }
        }
        (min_p, max_p, true)
    } else {
        (lo, hi, false)
    };
    if min_present == u64::MAX {
        return PostingPlan::Dense(DenseLayout {
            base: IndexKey::from(u64::MAX),
            slots: Count::from(2_usize),
            null_bucket: NullBucket::Absent,
        });
    }
    let key_count = u64::from(u32::from(input_rows));
    let offset_limit =
        (OFFSET_DENSE_FACTOR * key_count).clamp(OFFSET_DENSE_MIN, OFFSET_DENSE_MAX_SPAN);
    let Ok(delta) = u32::try_from(max_present - min_present) else {
        return PostingPlan::Sparse;
    };
    let span = u64::from(delta);
    let qualifies = if has_null {
        span < offset_limit || span < key_count
    } else {
        let zero_limit = (ZERO_DENSE_FACTOR * key_count).clamp(ZERO_DENSE_MIN, ZERO_DENSE_MAX_SPAN);
        max_present < zero_limit || span < offset_limit || span < key_count
    };
    let extra = if has_null { 3_u64 } else { 2_u64 };
    if qualifies && let Ok(slots) = usize::try_from(span + extra) {
        PostingPlan::Dense(DenseLayout {
            base: IndexKey::from(min_present),
            slots: Count::from(slots),
            null_bucket: if has_null {
                NullBucket::Present
            } else {
                NullBucket::Absent
            },
        })
    } else {
        PostingPlan::Sparse
    }
}

/// Pairs each finite input with its zero-based source row, up to the checked row count.
fn numbered_rows<I>(
    rows: I,
) -> Zip<I, impl DoubleEndedIterator<Item = RowNumber> + ExactSizeIterator>
where
    I: Iterator,
{
    rows.zip(SOURCE_ORDINALS.map(RowNumber::from))
}

/// Estimates initial hash capacity for an oversized (`> SCRATCH_CAPACITY`) sparse index using a
/// stack-allocated sample so high-cardinality columns avoid repeated rehashes without bloating
/// low-cardinality columns.
fn estimate_large_sparse_reserve(keys: &[IndexKey]) -> Count {
    const SAMPLE_LEN: usize = 512;
    let total = keys.len();
    let step = (total / SAMPLE_LEN).max(1);
    let mut sample = [0_u64; SAMPLE_LEN];
    let mut taken = 0_usize;
    for slot in &mut sample {
        let Some(&key) = keys.get(taken.saturating_mul(step)) else {
            break;
        };
        *slot = u64::from(key);
        taken += 1;
    }
    let slice = sample.get_mut(..taken).unwrap_or(&mut []);
    slice.sort_unstable();
    let mut distinct = usize::from(!slice.is_empty());
    for pair in slice.windows(2) {
        if let [prev, next] = pair
            && prev != next
        {
            distinct += 1;
        }
    }
    let reserve = if distinct <= 64 {
        distinct.saturating_mul(4).max(256)
    } else if distinct <= 480 {
        SCRATCH_CAPACITY
    } else if distinct <= 510 {
        (total / 8).max(SCRATCH_CAPACITY)
    } else {
        total
    };
    Count::from(reserve)
}

/// Mutable view of a worker's [`IndexSpare`] buffer pool during one index operation.
struct SparePool<'a>(&'a mut IndexSpare);

impl SparePool<'_> {
    /// Retain only within the original allocation budget.
    fn recycle(&mut self, index: ColumnIndex) -> Count {
        let index = index.0;
        self.retain_buffer(index.offsets);
        self.retain_buffer(index.rows);
        self.retain_map(index.spans);
        self.0.cells
    }

    /// Collects keys in worker scratch before timing the postings construction.
    fn prepare_keys(&mut self, keys: impl ExactSizeIterator<Item = IndexKey>) -> PostingInput {
        let count = keys.len();
        let input_rows = posting_count(count.into());
        if self.0.keys.capacity() < count.max(1) {
            // Collecting a fresh Vec::IntoIter can transfer its allocation directly.
            self.0.keys = Vec::new();
            self.0.keys = keys.collect();
        } else {
            self.0.keys.clear();
            if self.0.keys.capacity() > SCRATCH_CAPACITY {
                self.0.keys.shrink_to(SCRATCH_CAPACITY);
            }
            self.0.keys.extend(keys);
        }
        assert_eq!(
            self.0.keys.len(),
            count,
            "index iterator length did not match its keys"
        );
        PostingInput {
            buffer: core::mem::take(&mut self.0.keys),
            input_rows,
        }
    }

    /// Prefix-sums counts by key, then scatters source ordinals in input order.
    fn build_dense(&mut self, keys: &[IndexKey], layout: DenseLayout) -> ColumnIndex {
        let slot_count = usize::from(layout.slots);
        let base = u64::from(layout.base);
        let null_slot = slot_count.saturating_sub(2);
        // Pop `rows` first and `offsets` second to match `give_back` LIFO retention order.
        let mut rows = self.take_fitting_buffer(Count::from(keys.len()));
        let mut offsets = self.take_fitting_buffer(layout.slots);
        offsets.resize(slot_count, RowNumber::from(0));
        // The layout checks the full non-null span before either buffer is borrowed.
        // Unlike the original keys, these deltas fit a posting ordinal.
        let bucket = |key: IndexKey| {
            let raw = u64::from(key);
            if layout.null_bucket == NullBucket::Present && raw == u64::MAX {
                return null_slot;
            }
            let [first, second, third, fourth, ..] = (raw - base).to_le_bytes();
            usize::from(Half::from(u32::from_le_bytes([
                first, second, third, fourth,
            ])))
        };
        for &key in keys {
            if let Some(count) = offsets.get_mut(bucket(key) + 1) {
                *count = RowNumber::from(u32::from(*count) + 1);
            }
        }
        let mut total = 0_u32;
        for count in &mut offsets {
            total += u32::from(*count);
            *count = RowNumber::from(total);
        }
        rows.resize(keys.len(), RowNumber::from(0));
        let cursors = self.take_cursors();
        cursors.extend(offsets.iter().take(slot_count - 1).copied());
        for (&key, ordinal) in numbered_rows(keys.iter()) {
            if let Some(cursor) = cursors.get_mut(bucket(key)) {
                if let Some(row) = rows.get_mut(usize::from(Half::from(u32::from(*cursor)))) {
                    *row = ordinal;
                }
                *cursor = RowNumber::from(u32::from(*cursor) + 1);
            }
        }
        let present_buckets = Count::from(slot_count.saturating_sub(
            if layout.null_bucket == NullBucket::Present {
                2
            } else {
                1
            },
        ));
        ColumnIndex(PostingStorage {
            base: layout.base,
            present_buckets,
            null_bucket: layout.null_bucket,
            offsets,
            spans: FxHashMap::default(),
            rows,
        })
    }

    /// Chains source rows by key, then writes each posting in input order.
    fn build_sparse(&mut self, keys: &[IndexKey]) -> ColumnIndex {
        let mut spans = if keys.len() <= SCRATCH_CAPACITY {
            self.take_map(Count::from(keys.len()))
        } else {
            let mut map = FxHashMap::default();
            map.reserve(usize::from(estimate_large_sparse_reserve(keys)));
            map
        };
        let order = self.take_order();
        order.reserve_exact(keys.len());
        for (&key, ordinal) in numbered_rows(keys.iter()) {
            let ord = u32::from(ordinal);
            let span = spans.entry(key).or_insert(PostingRange {
                start: ord.into(),
                length: 0.into(),
            });
            if u32::from(span.length) == 0 {
                order.push(ordinal);
                span.length = 1.into();
            } else {
                order.push(RowNumber::from(u32::from(span.start)));
                span.start = ord.into();
                span.length = (u32::from(span.length) + 1).into();
            }
        }
        let mut rows = self.take_fitting_buffer(Count::from(keys.len()));
        rows.reserve_exact(keys.len().saturating_sub(rows.len()));
        rows.resize(keys.len(), RowNumber::from(0));
        let mut offset = 0_u32;
        let mut unfilled = rows.as_mut_slice();
        for ((key, &first_link), ordinal) in numbered_rows(keys.iter().zip(self.0.order.iter())) {
            // A key's first source row links to itself. Lay out its group exactly once.
            if first_link != ordinal {
                continue;
            }
            let Some(span) = spans.get_mut(key) else {
                continue;
            };
            let length = u32::from(span.length);
            let (posting, remaining) = unfilled.split_at_mut(usize::from(span.length));
            unfilled = remaining;
            let head = RowNumber::from(u32::from(span.start));
            if length == 1 {
                if let Some(only) = posting.first_mut() {
                    *only = head;
                }
            } else {
                Self::write_posting_chain(posting, self.0.order.as_slice(), head);
            }
            span.start = offset.into();
            offset += length;
        }
        if self.0.order.capacity() > SCRATCH_CAPACITY {
            self.0.order = Vec::new();
        }
        ColumnIndex(PostingStorage {
            base: IndexKey::from(0),
            present_buckets: Count::from(0),
            null_bucket: NullBucket::Absent,
            offsets: Vec::new(),
            spans,
            rows,
        })
    }

    /// Walk one sparse predecessor chain in reverse, writing source rows in input order.
    fn write_posting_chain(
        posting: &mut [RowNumber],
        order_slice: &[RowNumber],
        mut row: RowNumber,
    ) {
        for output in posting.iter_mut().rev() {
            *output = row;
            if let Some(&previous) = order_slice.get(usize::from(Half::from(u32::from(row)))) {
                row = previous;
            }
        }
    }

    /// Reuses the scatter cursors for a dense build.
    fn take_cursors(&mut self) -> &mut Vec<RowNumber> {
        self.0.fill.clear();
        if self.0.fill.capacity() > SCRATCH_CAPACITY {
            self.0.fill.shrink_to(SCRATCH_CAPACITY);
        }
        &mut self.0.fill
    }

    /// Reuses the per-row predecessor links for a sparse build.
    fn take_order(&mut self) -> &mut Vec<RowNumber> {
        self.0.order.clear();
        if self.0.order.capacity() > SCRATCH_CAPACITY {
            self.0.order.shrink_to(SCRATCH_CAPACITY);
        }
        &mut self.0.order
    }

    /// Returns all fitting scratch together; a large build frees the entire scratch set.
    fn return_scratch(&mut self, keys: Vec<IndexKey>) {
        if keys.capacity() <= SCRATCH_CAPACITY
            && self.0.order.capacity() <= SCRATCH_CAPACITY
            && self.0.fill.capacity() <= SCRATCH_CAPACITY
        {
            self.0.keys = keys;
        } else {
            self.0.keys = Vec::new();
            self.0.fill = Vec::new();
            self.0.order = Vec::new();
        }
    }

    /// Takes a cleared sparse map, reserving up to the build limit for its input without evicting
    /// pooled small maps on oversized builds that `retain_map` would subsequently discard.
    fn take_map(&mut self, count: Count) -> FxHashMap<IndexKey, PostingRange> {
        let need = usize::from(count);
        let mut map = if need <= MAP_CAPACITY {
            self.0.maps.pop().unwrap_or_default()
        } else {
            FxHashMap::default()
        };
        map.reserve(need.min(SCRATCH_CAPACITY));
        map
    }

    /// Withdraws a retained buffer whose capacity fits `needed` without vastly overshooting it,
    /// preferring a buffer that already has enough capacity to avoid reallocation while preventing
    /// tiny live tables from pinning oversized buffers retained by earlier large builds.
    fn take_fitting_buffer(&mut self, needed: Count) -> Vec<RowNumber> {
        let need = usize::from(needed);
        let max_cap = need.saturating_mul(4).max(REUSE_MIN_CAP);
        let pos = self
            .0
            .buffers
            .iter()
            .rposition(|buf| buf.capacity() >= need && buf.capacity() <= max_cap)
            .or_else(|| {
                self.0
                    .buffers
                    .iter()
                    .rposition(|buf| buf.capacity() <= max_cap)
            });
        if let Some(pos) = pos {
            let buffer = self.0.buffers.swap_remove(pos);
            self.0.cells = Count::from(usize::from(self.0.cells) - buffer.capacity());
            buffer
        } else {
            Vec::new()
        }
    }

    /// Returns a row or offset buffer if the worker has room to keep it.
    fn retain_buffer(&mut self, mut buffer: Vec<RowNumber>) {
        let room = buffer.capacity();
        if room > 0 && room <= IX_CELLS - usize::from(self.0.cells) {
            buffer.clear();
            self.0.cells = Count::from(usize::from(self.0.cells) + room);
            self.0.buffers.push(buffer);
        }
    }

    /// Keeps a fitting sparse map for a subsequent index.
    fn retain_map(&mut self, mut map: FxHashMap<IndexKey, PostingRange>) {
        if map.capacity() > 0 && map.capacity() <= MAP_CAPACITY && self.0.maps.len() < MAP_COUNT {
            map.clear();
            self.0.maps.push(map);
        }
    }
}

impl Debug for ColumnIndex {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        let data = &self.0;
        f.debug_struct(stringify!(ColumnIndex))
            .field(stringify!(offsets), &data.offsets)
            .field(stringify!(spans), &data.spans)
            .field(stringify!(rows), &data.rows)
            .finish()
    }
}

impl Clone for IndexSpare {
    fn clone(&self) -> Self {
        // Retained arrays are cleared. Cloning their contents would lose their capacity
        // while copying the capacity charge, leaving a worker with phantom allocations.
        Self::empty()
    }
}

impl Debug for IndexSpare {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        let cursors = core::fmt::from_fn(|output| {
            output
                .debug_list()
                .entries(self.fill.iter().copied().map(u32::from))
                .finish()
        });
        f.debug_struct(stringify!(IndexSpare))
            .field(stringify!(keys), &self.keys)
            .field(stringify!(fill), &cursors)
            .field(stringify!(order), &self.order)
            .field(stringify!(buffers), &self.buffers)
            .field(stringify!(maps), &self.maps)
            .field(stringify!(cells), &usize::from(self.cells))
            .finish()
    }
}

#[cfg(test)]
impl<I> AsRef<IndexSpare> for RowLookupService<I> {
    fn as_ref(&self) -> &IndexSpare {
        &self.spare
    }
}
