//! Compressed, ordered postings for one or several indexed words.

use super::constants::{
    DENSE_FACTOR, DENSE_MIN, IX_CELLS, KEY_MULTIPLIER, MAP_CAPACITY, MAP_COUNT, SCRATCH_CAPACITY,
};
use super::types::{
    ColumnIndex, IndexCounter, IndexKey, IndexSpare, KeyedRow, PostingRange, PostingStorage,
    TablePoint,
};
use crate::table::types::{CellWord, Count, MatchedRows, RowCount, RowNumber};
use instrumentation::{Instruments, MeasurementCount};
use rustc_hash::FxHashMap;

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

/// Reads each row's key once and builds its postings.
///
/// # Panics
///
/// The row count must fit the index's 32-bit posting offsets.
pub fn build<I>(
    rows: RowCount,
    key: impl Fn(RowNumber) -> IndexKey,
    spare: &mut IndexSpare,
    kit: &I,
) -> ColumnIndex
where
    I: Instruments,
{
    let count = u32::try_from(usize::from(rows));
    assert!(count.is_ok(), "posting offsets exceed the row number range");
    let mut keys = take_keys(spare);
    keys.extend((0..count.unwrap_or_default()).map(|row| key(RowNumber::from(row))));
    from_keys(rows, keys, spare, kit)
}

/// Builds postings from one key per row, recycling the caller's key vector.
///
/// # Panics
///
/// Rows must fit 32-bit posting offsets and each row must have one key.
pub fn from_keys<I>(
    rows: RowCount,
    keys: Vec<IndexKey>,
    spare: &mut IndexSpare,
    kit: &I,
) -> ColumnIndex
where
    I: Instruments,
{
    let count = usize::from(rows);
    assert_eq!(count, keys.len(), "an index needs one key per row");
    let length = u32::try_from(count);
    assert!(
        length.is_ok(),
        "posting offsets exceed the row number range"
    );
    let start = kit.enter(TablePoint::BuildIndex.into());
    let maximum = keys.iter().copied().max().map_or(0, u64::from);
    let dense_limit = (DENSE_FACTOR * u64::from(length.unwrap_or_default())).max(DENSE_MIN);
    let index = if count > 0
        && maximum < dense_limit
        && let Ok(slots) = usize::try_from(maximum + 2)
    {
        dense(&keys, Count::from(slots), spare)
    } else {
        sparse(&keys, spare)
    };
    return_scratch(spare, keys);
    kit.leave(
        start,
        &[
            MeasurementCount {
                name: IndexCounter::InputKeys.into(),
                value: u64::from(length.unwrap_or_default()).into(),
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

/// Prefix-sums counts by key, then scatters source ordinals in input order.
fn dense(keys: &[IndexKey], slots: Count, spare: &mut IndexSpare) -> ColumnIndex {
    let mut offsets = take_buffer(spare);
    offsets.resize(usize::from(slots), RowNumber::from(0));
    for key in keys {
        let index = usize::try_from(u64::from(*key)).unwrap_or_default();
        if let Some(count) = offsets.get_mut(index + 1) {
            *count = RowNumber::from(u32::from(*count) + 1);
        }
    }
    let mut total = 0_u32;
    for count in &mut offsets {
        total += u32::from(*count);
        *count = RowNumber::from(total);
    }
    let mut rows = take_buffer(spare);
    rows.resize(keys.len(), RowNumber::from(0));
    let cursors = take_cursors(spare);
    cursors.extend(offsets.iter().take(usize::from(slots) - 1).copied());
    for (ordinal, key) in (0_u32..).zip(keys) {
        let index = usize::try_from(u64::from(*key)).unwrap_or_default();
        if let Some(cursor) = cursors.get_mut(index) {
            if let Some(row) = rows.get_mut(usize::try_from(u32::from(*cursor)).unwrap_or_default())
            {
                *row = RowNumber::from(ordinal);
            }
            *cursor = RowNumber::from(u32::from(*cursor) + 1);
        }
    }
    PostingStorage {
        offsets,
        spans: FxHashMap::default(),
        rows,
    }
    .into()
}

/// Sorts by key and source ordinal, then records each equal-key run once.
fn sparse(keys: &[IndexKey], spare: &mut IndexSpare) -> ColumnIndex {
    let mut spans = take_map(spare, Count::from(keys.len()));
    let mut rows = take_buffer(spare);
    let order = take_order(spare);
    order.extend((0_u32..).zip(keys).map(|(row, key)| KeyedRow {
        key: *key,
        row: RowNumber::from(row),
    }));
    order.sort_unstable();
    let mut start = 0_u32;
    for group in order.chunk_by(|left, right| left.key == right.key) {
        if let Some(first) = group.first() {
            let length = u32::try_from(group.len()).unwrap_or_default();
            let _previous = spans.insert(
                first.key,
                PostingRange {
                    start: start.into(),
                    length: length.into(),
                },
            );
            start += length;
        }
    }
    rows.extend(order.iter().map(|entry| entry.row));
    PostingStorage {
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
/// use ryo_table::{IndexKey, IndexSpare, RowNumber};
/// use ryo_table::row_lookup::service::{from_keys, get};
///
/// let keys = [7, 3, 7, 5, 7].map(IndexKey::from).to_vec();
/// let index = from_keys(keys.len().into(), keys, &mut IndexSpare::default(), &Off);
///
/// assert_eq!(get(&index, 7.into()).0, [0, 2, 4].map(RowNumber::from));
/// assert!(get(&index, 9.into()).0.is_empty());
/// ```
#[must_use = "read the returned posting list to find the rows matching this key"]
pub fn get(index: &ColumnIndex, key: IndexKey) -> MatchedRows<'_> {
    let index = index.as_ref();
    let range = if index.offsets.is_empty() {
        index.spans.get(&key).map(|posting| {
            let start = u32::from(posting.start);
            start..start + u32::from(posting.length)
        })
    } else {
        index
            .offsets
            .get(usize::try_from(u64::from(key)).unwrap_or(usize::MAX)..)
            .and_then(|tail| tail.first_chunk::<2>())
            .map(|&[start, end]| u32::from(start)..u32::from(end))
    };
    MatchedRows(
        range
            .and_then(|range| {
                index.rows.get(
                    usize::try_from(range.start).unwrap_or(usize::MAX)
                        ..usize::try_from(range.end).unwrap_or(usize::MAX),
                )
            })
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

/// Takes the cleared key scratch for a new index build.
pub fn take_keys(spare: &mut IndexSpare) -> Vec<IndexKey> {
    let spare = spare.as_mut();
    let mut keys = core::mem::take(&mut spare.keys);
    keys.clear();
    keys
}

/// Reuses the scatter cursors for a dense build.
fn take_cursors(spare: &mut IndexSpare) -> &mut Vec<RowNumber> {
    let spare = spare.as_mut();
    spare.fill.clear();
    &mut spare.fill
}

/// Reuses the key/ordinal pairs for a sparse build.
pub(super) fn take_order(spare: &mut IndexSpare) -> &mut Vec<KeyedRow> {
    let spare = spare.as_mut();
    spare.order.clear();
    &mut spare.order
}

/// Returns all fitting scratch together; a large build frees the entire scratch set.
fn return_scratch(spare: &mut IndexSpare, keys: Vec<IndexKey>) {
    let spare = spare.as_mut();
    if keys.capacity() <= SCRATCH_CAPACITY && spare.order.capacity() <= SCRATCH_CAPACITY {
        spare.keys = keys;
    } else {
        spare.keys = Vec::new();
        spare.fill = Vec::new();
        spare.order = Vec::new();
    }
}

/// Takes a cleared sparse map, reserving up to the build limit for its input.
pub(super) fn take_map(spare: &mut IndexSpare, count: Count) -> FxHashMap<IndexKey, PostingRange> {
    let spare = spare.as_mut();
    let mut map = spare.maps.pop().unwrap_or_default();
    map.reserve(usize::from(count).min(SCRATCH_CAPACITY));
    map
}

/// Withdraws a row or offset buffer and releases its retention budget.
pub(super) fn take_buffer(spare: &mut IndexSpare) -> Vec<RowNumber> {
    let spare = spare.as_mut();
    let buffer = spare.buffers.pop().unwrap_or_default();
    spare.cells = Count::from(usize::from(spare.cells) - buffer.capacity());
    buffer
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
