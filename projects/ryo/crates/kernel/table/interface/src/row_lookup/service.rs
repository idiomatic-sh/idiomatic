//! Compressed, ordered postings for one or several indexed words.

use super::constants::{
    IX_CELLS, KEY_MULTIPLIER, MAP_CAPACITY, MAP_COUNT, OFFSET_DENSE_FACTOR, OFFSET_DENSE_MAX_SPAN,
    OFFSET_DENSE_MIN, REUSE_MIN_CAP, SCRATCH_CAPACITY, SOURCE_ORDINALS, ZERO_DENSE_FACTOR,
    ZERO_DENSE_MAX_SPAN, ZERO_DENSE_MIN,
};
use super::types::{
    ColumnIndex, IndexCounter, IndexKey, IndexSpare, NullBucket, PostingRange, PostingStorage,
    TablePoint,
};
use crate::table::types::{CellWord, Count, MatchedRows, RowNumber};
use instrumentation::{Instruments, MeasurementCount};
use rustc_hash::FxHashMap;
use std::collections::hash_map::Entry;

impl From<TablePoint> for instrumentation::PointName {
    fn from(point: TablePoint) -> Self {
        Self::from(<&'static str>::from(point))
    }
}

impl From<IndexCounter> for instrumentation::CountName {
    fn from(counter: IndexCounter) -> Self {
        Self::from(<&'static str>::from(counter))
    }
}

/// Builds worker-local postings with the instruments selected at composition.
#[derive(Clone, Copy, Debug)]
pub struct IndexBuilder<I> {
    /// The worker's measurement capability.
    instruments: I,
}

impl<I: Instruments> IndexBuilder<I> {
    /// Injects the worker's instruments once for subsequent builds.
    pub const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Builds ordered postings from one key per input row. The first key belongs to row zero.
    ///
    /// # Panics
    ///
    /// The input length must fit 32-bit posting offsets and agree with the iterator.
    pub fn build(
        &self,
        keys: impl ExactSizeIterator<Item = IndexKey>,
        spare: &mut IndexSpare,
    ) -> ColumnIndex {
        let buffer = prepare_keys(keys, spare);
        let input_rows = u64::try_from(buffer.len()).unwrap_or_default();
        let start = self.instruments.enter(TablePoint::BuildIndex.into());
        let index = postings(&buffer, spare);
        return_scratch(spare, buffer);
        self.instruments.leave(
            start,
            &[
                MeasurementCount {
                    name: IndexCounter::InputKeys.into(),
                    value: input_rows.into(),
                },
                MeasurementCount {
                    name: IndexCounter::Postings.into(),
                    value: u64::try_from(index.as_ref().rows.len())
                        .unwrap_or_default()
                        .into(),
                },
            ],
        );
        index
    }
}

/// Collects keys in worker scratch before timing the postings construction.
fn prepare_keys(
    keys: impl ExactSizeIterator<Item = IndexKey>,
    spare: &mut IndexSpare,
) -> Vec<IndexKey> {
    let count = keys.len();
    let length = u32::try_from(count);
    assert!(
        length.is_ok(),
        "posting offsets exceed the row number range"
    );
    let scratch = &mut spare.as_mut().keys;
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
    core::mem::take(scratch)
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
fn postings(keys: &[IndexKey], spare: &mut IndexSpare) -> ColumnIndex {
    if keys.is_empty() {
        return PostingStorage {
            base: IndexKey::from(0),
            present_buckets: Count::from(0),
            null_bucket: NullBucket::Absent,
            offsets: Vec::new(),
            spans: FxHashMap::default(),
            rows: Vec::new(),
        }
        .into();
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
    let key_count = u64::try_from(keys.len()).unwrap_or_default();
    let offset_limit =
        (OFFSET_DENSE_FACTOR * key_count).clamp(OFFSET_DENSE_MIN, OFFSET_DENSE_MAX_SPAN);
    let span = max_present - min_present;
    let qualifies = if has_null {
        span < offset_limit || span < key_count
    } else {
        let zero_limit = (ZERO_DENSE_FACTOR * key_count).clamp(ZERO_DENSE_MIN, ZERO_DENSE_MAX_SPAN);
        max_present < zero_limit || span < offset_limit || span < key_count
    };
    let extra = if has_null { 3_u64 } else { 2_u64 };
    if qualifies
        && let Some(slot_span) = span.checked_add(extra)
        && let Ok(slots) = usize::try_from(slot_span)
    {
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
pub(super) fn numbered_rows<I>(
    rows: I,
) -> std::iter::Zip<I, impl DoubleEndedIterator<Item = RowNumber> + ExactSizeIterator>
where
    I: Iterator,
{
    rows.zip(SOURCE_ORDINALS.map(RowNumber::from))
}

/// Prefix-sums counts by key, then scatters source ordinals in input order.
fn dense(keys: &[IndexKey], layout: DenseLayout, spare: &mut IndexSpare) -> ColumnIndex {
    let slot_count = usize::from(layout.slots);
    let base = u64::from(layout.base);
    let null_slot = slot_count.saturating_sub(2);
    // Pop `rows` first and `offsets` second to match `give_back` LIFO retention order.
    let mut rows = take_fitting_buffer(spare, Count::from(keys.len()));
    let mut offsets = take_fitting_buffer(spare, layout.slots);
    offsets.resize(slot_count, RowNumber::from(0));
    if layout.null_bucket == NullBucket::Absent {
        for &key in keys {
            let index = usize::try_from(u64::from(key) - base).unwrap_or_default();
            if let Some(count) = offsets.get_mut(index + 1) {
                *count = RowNumber::from(u32::from(*count) + 1);
            }
        }
    } else {
        for &key in keys {
            let raw = u64::from(key);
            let index = if raw == u64::MAX {
                null_slot
            } else {
                usize::try_from(raw - base).unwrap_or_default()
            };
            if let Some(count) = offsets.get_mut(index + 1) {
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
            let index = usize::try_from(u64::from(key) - base).unwrap_or_default();
            if let Some(cursor) = cursors.get_mut(index) {
                if let Some(row) =
                    rows.get_mut(usize::try_from(u32::from(*cursor)).unwrap_or_default())
                {
                    *row = ordinal;
                }
                *cursor = RowNumber::from(u32::from(*cursor) + 1);
            }
        }
    } else {
        for (&key, ordinal) in numbered_rows(keys.iter()) {
            let raw = u64::from(key);
            let index = if raw == u64::MAX {
                null_slot
            } else {
                usize::try_from(raw - base).unwrap_or_default()
            };
            if let Some(cursor) = cursors.get_mut(index) {
                if let Some(row) =
                    rows.get_mut(usize::try_from(u32::from(*cursor)).unwrap_or_default())
                {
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
    PostingStorage {
        base: layout.base,
        present_buckets,
        null_bucket: layout.null_bucket,
        offsets,
        spans: FxHashMap::default(),
        rows,
    }
    .into()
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

/// Chains source rows by key, then writes each posting in input order.
fn sparse(keys: &[IndexKey], spare: &mut IndexSpare) -> ColumnIndex {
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
        let ord = u32::from(ordinal);
        match spans.entry(key) {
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
    for ((key, &first_link), ordinal) in numbered_rows(keys.iter().zip(spare.as_ref().order.iter()))
    {
        // A key's first source row links to itself. Lay out its group exactly once.
        if first_link != ordinal {
            continue;
        }
        let Some(span) = spans.get_mut(key) else {
            continue;
        };
        let length = u32::from(span.length);
        let (posting, remaining) =
            unfilled.split_at_mut(usize::try_from(length).unwrap_or_default());
        unfilled = remaining;
        let mut row = RowNumber::from(u32::from(span.start));
        if length == 1 {
            if let Some(only) = posting.first_mut() {
                *only = row;
            }
        } else {
            let order_slice = spare.as_ref().order.as_slice();
            for output in posting.iter_mut().rev() {
                *output = row;
                if let Some(&previous) =
                    order_slice.get(usize::try_from(u32::from(row)).unwrap_or_default())
                {
                    row = previous;
                }
            }
        }
        span.start = offset.into();
        offset += length;
    }
    if spare.as_ref().order.capacity() > SCRATCH_CAPACITY {
        spare.as_mut().order = Vec::new();
    }
    PostingStorage {
        base: IndexKey::from(0),
        present_buckets: Count::from(0),
        null_bucket: NullBucket::Absent,
        offsets: Vec::new(),
        spans,
        rows,
    }
    .into()
}

/// Borrows the zero-based row numbers that match a key, in their original input order.
/// A key absent from the index returns an empty slice.
///
/// # Examples
///
/// ```
/// use instrumentation::Off;
/// use ryo_table::{IndexBuilder, IndexKey, IndexSpare, RowNumber};
/// use ryo_table::row_lookup::service::get;
///
/// let keys = [7, 3, 7, 5, 7].map(IndexKey::from);
/// let indexes = IndexBuilder::new(Off);
/// let index = indexes.build(keys.into_iter(), &mut IndexSpare::default());
///
/// assert_eq!(get(&index, 7.into()).0, [0, 2, 4].map(RowNumber::from));
/// assert!(get(&index, 9.into()).0.is_empty());
/// ```
#[inline]
#[must_use = "read the returned posting list to find the rows matching this key"]
pub fn get(index: &ColumnIndex, key: IndexKey) -> MatchedRows<'_> {
    let index = index.as_ref();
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
    MatchedRows(
        index
            .rows
            .get(
                usize::try_from(range.start).unwrap_or(usize::MAX)
                    ..usize::try_from(range.end).unwrap_or(usize::MAX),
            )
            .unwrap_or_default(),
    )
}

/// Returns the index's storage to the worker's bounded spare.
pub fn give_back(index: ColumnIndex, spare: &mut IndexSpare) {
    let index = PostingStorage::from(index);
    retain_buffer(spare, index.offsets);
    retain_buffer(spare, index.rows);
    retain_map(spare, index.spans);
}

/// Returns a single word unchanged, or combines several words in column order.
pub fn key_of(mut cells: impl Iterator<Item = CellWord>) -> IndexKey {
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

/// Reuses the scatter cursors for a dense build.
fn take_cursors(spare: &mut IndexSpare) -> &mut Vec<RowNumber> {
    let spare = spare.as_mut();
    spare.fill.clear();
    &mut spare.fill
}

/// Reuses the per-row predecessor links for a sparse build.
pub(super) fn take_order(spare: &mut IndexSpare) -> &mut Vec<RowNumber> {
    let spare = spare.as_mut();
    spare.order.clear();
    &mut spare.order
}

/// Returns all fitting scratch together; a large build frees the entire scratch set.
fn return_scratch(spare: &mut IndexSpare, keys: Vec<IndexKey>) {
    let spare = spare.as_mut();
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
pub(super) fn take_map(spare: &mut IndexSpare, count: Count) -> FxHashMap<IndexKey, PostingRange> {
    let need = usize::from(count);
    let mut map = if need <= MAP_CAPACITY {
        spare.as_mut().maps.pop().unwrap_or_default()
    } else {
        FxHashMap::default()
    };
    map.reserve(need.min(SCRATCH_CAPACITY));
    map
}

/// Withdraws a row or offset buffer and releases its retention budget.
#[cfg(test)]
pub(super) fn take_buffer(spare: &mut IndexSpare) -> Vec<RowNumber> {
    let spare = spare.as_mut();
    let buffer = spare.buffers.pop().unwrap_or_default();
    spare.cells = Count::from(usize::from(spare.cells) - buffer.capacity());
    buffer
}

/// Withdraws a retained buffer whose capacity fits `needed` without vastly overshooting it,
/// preferring a buffer that already has enough capacity to avoid reallocation while preventing
/// tiny live tables from pinning oversized buffers retained by earlier large builds.
fn take_fitting_buffer(spare: &mut IndexSpare, needed: Count) -> Vec<RowNumber> {
    let spare = spare.as_mut();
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
pub(super) fn retain_buffer(spare: &mut IndexSpare, mut buffer: Vec<RowNumber>) {
    let spare = spare.as_mut();
    let room = buffer.capacity();
    if room > 0 && room <= IX_CELLS - usize::from(spare.cells) {
        buffer.clear();
        spare.cells = Count::from(usize::from(spare.cells) + room);
        spare.buffers.push(buffer);
    }
}

/// Keeps a fitting sparse map for a subsequent index.
pub(super) fn retain_map(spare: &mut IndexSpare, mut map: FxHashMap<IndexKey, PostingRange>) {
    let spare = spare.as_mut();
    if map.capacity() > 0 && map.capacity() <= MAP_CAPACITY && spare.maps.len() < MAP_COUNT {
        map.clear();
        spare.maps.push(map);
    }
}

impl core::fmt::Debug for ColumnIndex {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let data = self.as_ref();
        f.debug_struct(stringify!(ColumnIndex))
            .field(stringify!(offsets), &data.offsets)
            .field(stringify!(spans), &data.spans)
            .field(stringify!(rows), &data.rows)
            .finish()
    }
}

impl core::fmt::Debug for IndexSpare {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let data = self.as_ref();
        let cursors = core::fmt::from_fn(|output| {
            output
                .debug_list()
                .entries(data.fill.iter().copied().map(u32::from))
                .finish()
        });
        f.debug_struct(stringify!(IndexSpare))
            .field(stringify!(keys), &data.keys)
            .field(stringify!(fill), &cursors)
            .field(stringify!(order), &data.order)
            .field(stringify!(buffers), &data.buffers)
            .field(stringify!(maps), &data.maps)
            .field(stringify!(cells), &usize::from(data.cells))
            .finish()
    }
}
