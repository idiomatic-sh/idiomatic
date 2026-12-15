//! Index keys and posting records.

use crate::table::types::{Count, Half, RowNumber};
use rustc_hash::FxHashMap;

/// One complete posting build over a filled key list.
#[derive(strum::IntoStaticStr)]
pub(super) enum TablePoint {
    /// Build ordered postings from one key for each row.
    #[strum(serialize = "table.row_lookup.build")]
    BuildIndex,
}

/// Logical counts produced by a completed index build.
#[derive(strum::IntoStaticStr)]
pub(super) enum IndexCounter {
    /// Number of keys supplied to the build.
    #[strum(serialize = "rows_in")]
    InputKeys,
    /// Number of row postings actually written to the index.
    #[strum(serialize = "rows_out")]
    Postings,
}

/// The word identifying an index posting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct IndexKey(u64);

impl From<u64> for IndexKey {
    fn from(value: u64) -> Self {
        Self(value)
    }
}

impl From<IndexKey> for u64 {
    fn from(value: IndexKey) -> Self {
        value.0
    }
}

/// One run in the index's row array, in two compact posting words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PostingRange {
    /// Offset of the first matching row in the index.
    pub start: Half,
    /// Number of rows for this key.
    pub length: Half,
}

/// Whether a dense CSR index reserves a trailing sentinel bucket for `u64::MAX` (`NULL`) keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NullBucket {
    /// No separate `NULL` sentinel bucket is appended to `offsets`.
    Absent,
    /// The last logical bucket (`offsets.len() - 2`) stores postings for `u64::MAX`.
    Present,
}

/// The ordered rows for each key, in one array of row ordinals.
#[derive(PartialEq, Eq)]
pub struct ColumnIndex(PostingStorage);

/// Internal representation of the column index buffers.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct PostingStorage {
    /// Minimum present key subtracted from lookup keys in the dense CSR layout.
    pub base: IndexKey,
    /// Number of non-`NULL` present buckets (`0..present_buckets`) in `offsets`.
    pub present_buckets: Count,
    /// Whether the dense CSR layout includes a trailing sentinel bucket for `u64::MAX`.
    pub null_bucket: NullBucket,
    /// Dense indexes delimit each posting with two adjacent offsets.
    pub offsets: Vec<RowNumber>,
    /// Sparse indexes store each posting's starting ordinal and length.
    pub spans: FxHashMap<IndexKey, PostingRange>,
    /// Row ordinals grouped by key, in source order within each posting.
    pub rows: Vec<RowNumber>,
}

impl From<PostingStorage> for ColumnIndex {
    fn from(storage: PostingStorage) -> Self {
        Self(storage)
    }
}

impl From<ColumnIndex> for PostingStorage {
    fn from(value: ColumnIndex) -> Self {
        value.0
    }
}

impl AsRef<PostingStorage> for ColumnIndex {
    fn as_ref(&self) -> &PostingStorage {
        &self.0
    }
}

/// Working memory shared across index builds by one worker.
/// A clone starts a separate worker without borrowing or charging the original buffers.
#[derive(Default)]
pub struct IndexSpare(PostingBuffers);

/// Internal representation of the reusable index buffers.
#[derive(Default, Debug)]
pub(super) struct PostingBuffers {
    /// Input keys retained after a fitting build.
    pub keys: Vec<IndexKey>,
    /// Dense scatter cursor for every key.
    pub fill: Vec<RowNumber>,
    /// Previous source row for the same sparse key, reused across builds.
    pub order: Vec<RowNumber>,
    /// Free row and offset buffers sharing one capacity budget.
    pub buffers: Vec<Vec<RowNumber>>,
    /// Empty maps from earlier sparse indexes.
    pub maps: Vec<FxHashMap<IndexKey, PostingRange>>,
    /// Total capacity in free row and offset buffers.
    pub cells: Count,
}

impl AsMut<PostingBuffers> for IndexSpare {
    fn as_mut(&mut self) -> &mut PostingBuffers {
        &mut self.0
    }
}

impl AsRef<PostingBuffers> for IndexSpare {
    fn as_ref(&self) -> &PostingBuffers {
        &self.0
    }
}
