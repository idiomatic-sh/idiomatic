//! Compressed, ordered postings for one or several indexed words.

use super::constants::{
    IX_CELLS, KEY_MULTIPLIER, MAP_CAPACITY, MAP_COUNT, OFFSET_DENSE_FACTOR, OFFSET_DENSE_MAX_SPAN,
    OFFSET_DENSE_MIN, REUSE_MIN_CAP, SCRATCH_CAPACITY, SOURCE_ORDINALS, ZERO_DENSE_FACTOR,
    ZERO_DENSE_MAX_SPAN, ZERO_DENSE_MIN,
};
use super::interface::{FilePostingsServicePort, RowLookupServicePort};
use super::types::{
    ColumnIndex, ColumnLookup, IndexCounter, IndexKey, IndexSpare, NullBucket, PostingRange,
    PostingStorage, TablePoint,
};
use crate::table::types::{CellWord, Count, Half, MatchedRows, RowNumber};
use core::fmt::{Debug, Formatter, Result as FmtResult};
use instrumentation::{CountName, Instruments, MeasurementCount, PointName};
use rustc_hash::FxHashMap;
use std::borrow::Borrow;
use std::collections::hash_map::Entry;
use std::iter::Zip;

impl From<TablePoint> for PointName {
    fn from(point: TablePoint) -> Self {
        Self::from(<&'static str>::from(point))
    }
}

impl From<IndexCounter> for CountName {
    fn from(counter: IndexCounter) -> Self {
        Self::from(<&'static str>::from(counter))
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

impl<'a> From<&'a ColumnIndex> for ColumnLookup<'a> {
    #[inline]
    fn from(index: &'a ColumnIndex) -> Self {
        let storage = &index.0;
        if storage.offsets.is_empty() {
            Self::Sparse(index)
        } else {
            let present = usize::from(storage.present_buckets);
            let null_rows = if storage.null_bucket == NullBucket::Present
                && let Some(&[start, end]) = storage
                    .offsets
                    .get(present..)
                    .and_then(|tail| tail.first_chunk::<2>())
            {
                storage
                    .rows
                    .get(
                        usize::try_from(u32::from(start)).unwrap_or(usize::MAX)
                            ..usize::try_from(u32::from(end)).unwrap_or(usize::MAX),
                    )
                    .unwrap_or_default()
            } else {
                &[]
            };
            Self::Dense {
                base: u64::from(storage.base),
                present_buckets: u64::try_from(present).unwrap_or(0),
                null_rows,
                offsets: storage.offsets.as_slice(),
                rows: storage.rows.as_slice(),
            }
        }
    }
}

/// Direct lookup on a borrowed [`ColumnIndex`] without routing through a service reference.
#[inline]
fn index_rows(index: &ColumnIndex, key: IndexKey) -> MatchedRows<'_> {
    let storage = &index.0;
    let range = if storage.offsets.is_empty() {
        let Some(posting) = storage.spans.get(&key) else {
            return MatchedRows(&[]);
        };
        let start = u32::from(posting.start);
        start..start + u32::from(posting.length)
    } else {
        let raw = u64::from(key);
        let present = usize::from(storage.present_buckets);
        let delta = raw.wrapping_sub(u64::from(storage.base));
        let slot = if delta < u64::try_from(present).unwrap_or(0) {
            usize::try_from(delta).unwrap_or(usize::MAX)
        } else if storage.null_bucket == NullBucket::Present && raw == u64::MAX {
            present
        } else {
            return MatchedRows(&[]);
        };
        let Some(&[start, end]) = storage
            .offsets
            .get(slot..)
            .and_then(|tail| tail.first_chunk::<2>())
        else {
            return MatchedRows(&[]);
        };
        u32::from(start)..u32::from(end)
    };
    MatchedRows(
        storage
            .rows
            .get(
                usize::try_from(range.start).unwrap_or(usize::MAX)
                    ..usize::try_from(range.end).unwrap_or(usize::MAX),
            )
            .unwrap_or_default(),
    )
}

impl<'a> From<(&'a ColumnIndex, CellWord)> for MatchedRows<'a> {
    #[inline]
    fn from((index, key): (&'a ColumnIndex, CellWord)) -> Self {
        index_rows(index, IndexKey::from(u64::from(key)))
    }
}

impl<'a> From<(ColumnLookup<'a>, CellWord)> for MatchedRows<'a> {
    #[inline]
    fn from((lookup, key): (ColumnLookup<'a>, CellWord)) -> Self {
        match lookup {
            ColumnLookup::Unavailable => Self(&[]),
            ColumnLookup::Dense {
                base,
                present_buckets,
                null_rows,
                offsets,
                rows,
            } => {
                let raw = u64::from(key);
                let delta = raw.wrapping_sub(base);
                if delta < present_buckets {
                    let slot = usize::try_from(delta).unwrap_or(usize::MAX);
                    if let Some(&[start, end]) =
                        offsets.get(slot..).and_then(|tail| tail.first_chunk::<2>())
                    {
                        return Self(
                            rows.get(
                                usize::try_from(u32::from(start)).unwrap_or(usize::MAX)
                                    ..usize::try_from(u32::from(end)).unwrap_or(usize::MAX),
                            )
                            .unwrap_or_default(),
                        );
                    }
                    Self(&[])
                } else if raw == u64::MAX {
                    Self(null_rows)
                } else {
                    Self(&[])
                }
            }
            ColumnLookup::Sparse(index) => index_rows(index, IndexKey::from(u64::from(key))),
        }
    }
}

impl<I: Instruments> FilePostingsServicePort for RowLookupService<&I, &mut IndexSpare> {
    fn build(&mut self, keys: impl ExactSizeIterator<Item = IndexKey>) -> ColumnIndex {
        let buffers = &mut *self.spare;
        let input = prepare_keys(keys, buffers);
        let PostingInput { buffer, input_rows } = input;
        let start = self.instruments.enter(TablePoint::BuildIndex.into());
        let index = postings(&buffer, input_rows, buffers);
        return_scratch(buffers, buffer);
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

    fn build_slice(&mut self, keys: &[CellWord]) -> ColumnIndex {
        let buffers = &mut *self.spare;
        let input_rows = posting_count(keys.len().into());
        let start = self.instruments.enter(TablePoint::BuildIndex.into());
        let index = postings(keys, input_rows, buffers);
        trim_auxiliary_scratch(buffers);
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
        recycle(self.spare, index)
    }
}

impl<I: Instruments> RowLookupServicePort for RowLookupService<I> {
    type File<'a>
        = RowLookupService<&'a I, &'a mut IndexSpare>
    where
        Self: 'a;

    fn build(&mut self, keys: impl ExactSizeIterator<Item = IndexKey>) -> ColumnIndex {
        RowLookupService {
            instruments: &self.instruments,
            spare: &mut self.spare,
        }
        .build(keys)
    }

    fn build_slice(&mut self, keys: &[CellWord]) -> ColumnIndex {
        RowLookupService {
            instruments: &self.instruments,
            spare: &mut self.spare,
        }
        .build_slice(keys)
    }

    #[inline]
    fn get<'a>(&self, index: &'a ColumnIndex, key: IndexKey) -> MatchedRows<'a> {
        index_rows(index, key)
    }

    /// Returns the index's storage to the worker's bounded spare.
    fn give_back(&mut self, index: ColumnIndex) -> Count {
        recycle(&mut self.spare, index)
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

/// Retain only within the original allocation budget.
fn recycle(spare: &mut IndexSpare, index: ColumnIndex) -> Count {
    let index = index.0;
    retain_buffer(spare, index.offsets);
    retain_buffer(spare, index.rows);
    retain_map(spare, index.spans);
    spare.cells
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

/// Collects keys in worker scratch before timing the postings construction.
fn prepare_keys(
    keys: impl ExactSizeIterator<Item = IndexKey>,
    spare: &mut IndexSpare,
) -> PostingInput {
    let count = keys.len();
    let input_rows = posting_count(count.into());
    let scratch = &mut spare.keys;
    if scratch.capacity() < count.max(1) {
        // Collecting a fresh Vec::IntoIter can transfer its allocation directly.
        *scratch = Vec::new();
        *scratch = keys.collect();
    } else {
        scratch.clear();
        scratch.extend(keys);
    }
    assert_eq!(
        scratch.len(),
        count,
        "index iterator length did not match its keys"
    );
    PostingInput {
        buffer: core::mem::take(scratch),
        input_rows,
    }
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

/// Selects the dense CSR or sparse hash postings representation for the input words.
fn postings<K>(keys: &[K], input_rows: Half, spare: &mut IndexSpare) -> ColumnIndex
where
    K: Copy + Into<u64>,
{
    if keys.is_empty() {
        return ColumnIndex(PostingStorage {
            base: IndexKey::from(0),
            present_buckets: Count::from(0),
            null_bucket: NullBucket::Absent,
            offsets: Vec::new(),
            spans: FxHashMap::default(),
            rows: Vec::new(),
        });
    }
    let mut lo = u64::MAX;
    let mut hi = 0_u64;
    for &key in keys {
        let raw = key.into();
        lo = lo.min(raw);
        hi = hi.max(raw);
    }
    let (min_present, max_present, has_null) = if hi == u64::MAX {
        let mut min_p = u64::MAX;
        let mut max_p = 0_u64;
        for &key in keys {
            let raw = key.into();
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
        return dense(
            keys,
            DenseLayout {
                base: IndexKey::from(u64::MAX),
                slots: Count::from(2_usize),
                null_bucket: NullBucket::Absent,
            },
            spare,
        );
    }
    let key_count = u64::from(u32::from(input_rows));
    let offset_limit =
        (OFFSET_DENSE_FACTOR * key_count).clamp(OFFSET_DENSE_MIN, OFFSET_DENSE_MAX_SPAN);
    let Ok(delta) = u32::try_from(max_present - min_present) else {
        return sparse(keys, spare);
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
        dense(
            keys,
            DenseLayout {
                base: IndexKey::from(min_present),
                slots: Count::from(slots),
                null_bucket: if has_null {
                    NullBucket::Present
                } else {
                    NullBucket::Absent
                },
            },
            spare,
        )
    } else {
        sparse(keys, spare)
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

/// Prefix-sums counts by key, then scatters source ordinals in input order.
fn dense<K>(keys: &[K], layout: DenseLayout, spare: &mut IndexSpare) -> ColumnIndex
where
    K: Copy + Into<u64>,
{
    let slot_count = usize::from(layout.slots);
    let base = u64::from(layout.base);
    let null_slot = slot_count.saturating_sub(2);
    // Pop `rows` first and `offsets` second to match `give_back` LIFO retention order.
    let mut rows = take_fitting_buffer(spare, Count::from(keys.len()));
    let mut offsets = take_fitting_buffer(spare, layout.slots);
    offsets.resize(slot_count, RowNumber::from(0));
    if layout.null_bucket == NullBucket::Absent {
        for &key in keys {
            let idx = usize::try_from(key.into().wrapping_sub(base)).unwrap_or(usize::MAX);
            if let Some(count) = offsets.get_mut(idx.saturating_add(1)) {
                *count = RowNumber::from(u32::from(*count) + 1);
            }
        }
    } else {
        for &key in keys {
            let raw = key.into();
            let idx = if raw == u64::MAX {
                null_slot
            } else {
                usize::try_from(raw.wrapping_sub(base)).unwrap_or(usize::MAX)
            };
            if let Some(count) = offsets.get_mut(idx.saturating_add(1)) {
                *count = RowNumber::from(u32::from(*count) + 1);
            }
        }
    }
    let mut total = 0_u32;
    for count in &mut offsets {
        total += u32::from(*count);
        *count = RowNumber::from(total);
    }
    rows.resize(keys.len(), RowNumber::from(0));
    let cursors = take_cursors(spare);
    cursors.extend(offsets.iter().take(slot_count - 1).copied());
    if layout.null_bucket == NullBucket::Absent {
        for (&key, ordinal) in numbered_rows(keys.iter()) {
            let idx = usize::try_from(key.into().wrapping_sub(base)).unwrap_or(usize::MAX);
            if let Some(cursor) = cursors.get_mut(idx) {
                let dst = usize::try_from(u32::from(*cursor)).unwrap_or(usize::MAX);
                if let Some(row) = rows.get_mut(dst) {
                    *row = ordinal;
                }
                *cursor = RowNumber::from(u32::from(*cursor) + 1);
            }
        }
    } else {
        for (&key, ordinal) in numbered_rows(keys.iter()) {
            let raw = key.into();
            let idx = if raw == u64::MAX {
                null_slot
            } else {
                usize::try_from(raw.wrapping_sub(base)).unwrap_or(usize::MAX)
            };
            if let Some(cursor) = cursors.get_mut(idx) {
                let dst = usize::try_from(u32::from(*cursor)).unwrap_or(usize::MAX);
                if let Some(row) = rows.get_mut(dst) {
                    *row = ordinal;
                }
                *cursor = RowNumber::from(u32::from(*cursor) + 1);
            }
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

/// Estimates initial hash capacity for an oversized (`> SCRATCH_CAPACITY`) sparse index using a
/// stack-allocated sample so high-cardinality columns avoid repeated rehashes without bloating
/// low-cardinality columns.
fn estimate_large_sparse_reserve<K>(keys: &[K]) -> Count
where
    K: Copy + Into<u64>,
{
    const SAMPLE_LEN: usize = 512;
    let total = keys.len();
    let step = (total / SAMPLE_LEN).max(1);
    let mut sample = [0_u64; SAMPLE_LEN];
    let mut taken = 0_usize;
    for slot in &mut sample {
        let Some(&key) = keys.get(taken.saturating_mul(step)) else {
            break;
        };
        *slot = key.into();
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

/// Chains source rows by key, then writes each posting in input order.
fn sparse<K>(keys: &[K], spare: &mut IndexSpare) -> ColumnIndex
where
    K: Copy + Into<u64>,
{
    let mut spans = if keys.len() <= SCRATCH_CAPACITY {
        take_map(spare, Count::from(keys.len()))
    } else {
        let mut map = FxHashMap::default();
        map.reserve(usize::from(estimate_large_sparse_reserve(keys)));
        map
    };
    let order = take_order(spare);
    order.reserve_exact(keys.len());
    for (&key, ordinal) in numbered_rows(keys.iter()) {
        let index_key = IndexKey::from(key.into());
        let ord = u32::from(ordinal);
        match spans.entry(index_key) {
            Entry::Vacant(slot) => {
                let _inserted = slot.insert(PostingRange {
                    start: ord.into(),
                    length: 1.into(),
                });
                order.push(ordinal);
            }
            Entry::Occupied(mut slot) => {
                let span = slot.get_mut();
                order.push(RowNumber::from(u32::from(span.start)));
                span.start = ord.into();
                span.length = (u32::from(span.length) + 1).into();
            }
        }
    }
    let mut rows = take_fitting_buffer(spare, Count::from(keys.len()));
    rows.reserve_exact(keys.len().saturating_sub(rows.len()));
    rows.resize(keys.len(), RowNumber::from(0));
    let mut offset = 0_u32;
    let mut unfilled = rows.as_mut_slice();
    for ((&key, &first_link), ordinal) in numbered_rows(keys.iter().zip(spare.order.iter())) {
        // A key's first source row links to itself. Lay out its group exactly once.
        if first_link != ordinal {
            continue;
        }
        let index_key = IndexKey::from(key.into());
        let Some(span) = spans.get_mut(&index_key) else {
            continue;
        };
        let length = u32::from(span.length);
        let (posting, remaining) = unfilled.split_at_mut(usize::from(span.length));
        unfilled = remaining;
        let mut row = RowNumber::from(u32::from(span.start));
        if length == 1 {
            if let Some(only) = posting.first_mut() {
                *only = row;
            }
        } else {
            let order_slice = spare.order.as_slice();
            for output in posting.iter_mut().rev() {
                *output = row;
                if let Some(&previous) = order_slice.get(usize::from(Half::from(u32::from(row)))) {
                    row = previous;
                }
            }
        }
        span.start = offset.into();
        offset += length;
    }
    if spare.order.capacity() > SCRATCH_CAPACITY {
        spare.order = Vec::new();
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

/// Reuses the scatter cursors for a dense build.
fn take_cursors(spare: &mut IndexSpare) -> &mut Vec<RowNumber> {
    spare.fill.clear();
    &mut spare.fill
}

/// Reuses the per-row predecessor links for a sparse build.
fn take_order(spare: &mut IndexSpare) -> &mut Vec<RowNumber> {
    spare.order.clear();
    &mut spare.order
}

/// Trims auxiliary scratch buffers after a zero-copy slice build exceeds the retention cap.
fn trim_auxiliary_scratch(spare: &mut IndexSpare) {
    if spare.order.capacity() > SCRATCH_CAPACITY || spare.fill.capacity() > SCRATCH_CAPACITY {
        spare.fill = Vec::new();
        spare.order = Vec::new();
    }
}

/// Returns all fitting scratch together; a large build frees the entire scratch set.
fn return_scratch(spare: &mut IndexSpare, keys: Vec<IndexKey>) {
    if keys.capacity() <= SCRATCH_CAPACITY
        && spare.order.capacity() <= SCRATCH_CAPACITY
        && spare.fill.capacity() <= SCRATCH_CAPACITY
    {
        spare.keys = keys;
    } else {
        spare.keys = Vec::new();
        spare.fill = Vec::new();
        spare.order = Vec::new();
    }
}

/// Takes a cleared sparse map, reserving up to the build limit for its input without evicting
/// pooled small maps on oversized builds that `retain_map` would subsequently discard.
fn take_map(spare: &mut IndexSpare, count: Count) -> FxHashMap<IndexKey, PostingRange> {
    let need = usize::from(count);
    let mut map = if need <= MAP_CAPACITY {
        spare.maps.pop().unwrap_or_default()
    } else {
        FxHashMap::default()
    };
    map.reserve(need.min(SCRATCH_CAPACITY));
    map
}

/// Withdraws a retained buffer whose capacity fits `needed` without vastly overshooting it,
/// preferring a buffer that already has enough capacity to avoid reallocation while preventing
/// tiny live tables from pinning oversized buffers retained by earlier large builds.
fn take_fitting_buffer(spare: &mut IndexSpare, needed: Count) -> Vec<RowNumber> {
    let need = usize::from(needed);
    let max_cap = need.saturating_mul(4).max(REUSE_MIN_CAP);
    let pos = spare
        .buffers
        .iter()
        .rposition(|buf| buf.capacity() >= need && buf.capacity() <= max_cap)
        .or_else(|| {
            spare
                .buffers
                .iter()
                .rposition(|buf| buf.capacity() <= max_cap)
        });
    if let Some(pos) = pos {
        let buffer = spare.buffers.swap_remove(pos);
        spare.cells = Count::from(usize::from(spare.cells) - buffer.capacity());
        buffer
    } else {
        Vec::new()
    }
}

/// Returns a row or offset buffer if the worker has room to keep it.
fn retain_buffer(spare: &mut IndexSpare, mut buffer: Vec<RowNumber>) {
    let room = buffer.capacity();
    if room > 0 && room <= IX_CELLS - usize::from(spare.cells) {
        buffer.clear();
        spare.cells = Count::from(usize::from(spare.cells) + room);
        spare.buffers.push(buffer);
    }
}

/// Keeps a fitting sparse map for a subsequent index.
fn retain_map(spare: &mut IndexSpare, mut map: FxHashMap<IndexKey, PostingRange>) {
    if map.capacity() > 0 && map.capacity() <= MAP_CAPACITY && spare.maps.len() < MAP_COUNT {
        map.clear();
        spare.maps.push(map);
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
        Self::default()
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
