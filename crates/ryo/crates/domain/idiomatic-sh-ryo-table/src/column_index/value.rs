//! Compressed, ordered postings for one or several indexed words.

use super::constants::{DENSE_FACTOR, DENSE_MIN, KEY_MULTIPLIER};
use super::index_spare::value::IndexSpare;
use super::types::{IndexKey, KeyedRow, Posting};
use crate::tables::types::{CellWord, MatchedRows, RowCount, RowNumber};
use rustc_hash::FxHashMap;

/// The ordered rows for each key, in one array of row ordinals.
#[derive(Debug)]
pub struct ColumnIndex {
    /// Dense indexes delimit each posting with two adjacent offsets.
    offsets: Vec<RowNumber>,
    /// Sparse indexes store each posting's starting ordinal and length.
    spans: FxHashMap<IndexKey, Posting>,
    /// Row ordinals in key order, stable within each posting.
    rows: Vec<RowNumber>,
}

impl ColumnIndex {
    /// Reads each row's key once and builds its postings.
    ///
    /// # Panics
    ///
    /// The row count must fit the index's 32-bit posting offsets.
    pub fn build(
        rows: RowCount,
        key: impl Fn(RowNumber) -> IndexKey,
        spare: &mut IndexSpare,
    ) -> Self {
        let count = u32::try_from(usize::from(rows));
        assert!(count.is_ok(), "posting offsets exceed the row number range");
        let mut keys = spare.keys();
        keys.extend((0..count.unwrap_or_default()).map(|row| key(RowNumber::from(row))));
        Self::from_keys(rows, keys, spare)
    }

    /// Builds postings from one key per row, recycling the caller's key vector.
    ///
    /// # Panics
    ///
    /// Rows must fit 32-bit posting offsets and each row must have one key.
    pub fn from_keys(rows: RowCount, keys: Vec<IndexKey>, spare: &mut IndexSpare) -> Self {
        let count = usize::from(rows);
        assert_eq!(count, keys.len(), "an index needs one key per row");
        let length = u32::try_from(count);
        assert!(
            length.is_ok(),
            "posting offsets exceed the row number range"
        );
        let maximum = keys.iter().copied().max().map_or(0, u64::from);
        let dense_limit = (DENSE_FACTOR * u64::from(length.unwrap_or_default())).max(DENSE_MIN);
        let index = if count > 0
            && maximum < dense_limit
            && let Ok(slots) = usize::try_from(maximum + 2)
        {
            Self::dense(&keys, slots, spare)
        } else {
            Self::sparse(&keys, spare)
        };
        spare.finish(keys);
        index
    }

    /// Prefix-sums counts by key, then scatters source ordinals in input order.
    fn dense(keys: &[IndexKey], slots: usize, spare: &mut IndexSpare) -> Self {
        let mut offsets = spare.buffer();
        offsets.resize(slots, RowNumber::from(0));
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
        let mut rows = spare.buffer();
        rows.resize(keys.len(), RowNumber::from(0));
        let cursors = spare.cursors();
        cursors.extend(offsets.iter().take(slots - 1).copied().map(u32::from));
        for (ordinal, key) in (0_u32..).zip(keys) {
            let index = usize::try_from(u64::from(*key)).unwrap_or_default();
            if let Some(cursor) = cursors.get_mut(index) {
                if let Some(row) = rows.get_mut(usize::try_from(*cursor).unwrap_or_default()) {
                    *row = RowNumber::from(ordinal);
                }
                *cursor += 1;
            }
        }
        Self {
            offsets,
            spans: FxHashMap::default(),
            rows,
        }
    }

    /// Sorts by key and source ordinal, then records each equal-key run once.
    fn sparse(keys: &[IndexKey], spare: &mut IndexSpare) -> Self {
        let mut spans = spare.map(keys.len());
        let mut rows = spare.buffer();
        let order = spare.ordered();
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
                    Posting {
                        start: start.into(),
                        length: length.into(),
                    },
                );
                start += length;
            }
        }
        rows.extend(order.iter().map(|entry| entry.row));
        Self {
            offsets: Vec::new(),
            spans,
            rows,
        }
    }

    /// Borrows the ordered posting for a key, empty for an absent key.
    #[must_use]
    pub fn get(&self, key: IndexKey) -> MatchedRows<'_> {
        let range = if self.offsets.is_empty() {
            self.spans.get(&key).map(|posting| {
                let start = u32::from(posting.start);
                start..start + u32::from(posting.length)
            })
        } else {
            self.offsets
                .get(usize::try_from(u64::from(key)).unwrap_or(usize::MAX)..)
                .and_then(|tail| tail.first_chunk::<2>())
                .map(|&[start, end]| u32::from(start)..u32::from(end))
        };
        MatchedRows(
            range
                .and_then(|range| {
                    self.rows.get(
                        usize::try_from(range.start).unwrap_or(usize::MAX)
                            ..usize::try_from(range.end).unwrap_or(usize::MAX),
                    )
                })
                .unwrap_or_default(),
        )
    }

    /// Returns the index's storage to the worker's bounded spare.
    pub fn give_back(self, spare: &mut IndexSpare) {
        spare.keep(self.offsets);
        spare.keep(self.rows);
        spare.keep_map(self.spans);
    }

    /// Returns a single word unchanged, or combines several words in column order.
    pub fn key_of(mut cells: impl Iterator<Item = CellWord>) -> IndexKey {
        let Some(first) = cells.next().map(u64::from) else {
            return IndexKey::from(0);
        };
        let Some(second) = cells.next() else {
            return IndexKey::from(first);
        };
        let combine = |hash: u64, cell: CellWord| {
            (hash.rotate_left(5) ^ u64::from(cell)).wrapping_mul(KEY_MULTIPLIER)
        };
        let hash = combine(first.wrapping_mul(KEY_MULTIPLIER), second);
        IndexKey::from(cells.fold(hash, combine))
    }
}
