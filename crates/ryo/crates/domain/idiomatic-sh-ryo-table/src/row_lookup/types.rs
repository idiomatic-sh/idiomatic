//! Index keys and posting records.

use crate::table::types::{Half, RowNumber};
use rustc_hash::FxHashMap;

/// One complete posting build over a filled key list.
pub(super) enum TablePoint {
    BuildIndex,
}

impl From<TablePoint> for ryo_measure::PointName {
    fn from(point: TablePoint) -> Self {
        match point {
            TablePoint::BuildIndex => Self::from("table.row_lookup.build"),
        }
    }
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

/// A sparse build sorts by key, then source row ordinal.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct KeyedRow {
    /// The posting key.
    pub key: IndexKey,
    /// The source ordinal.
    pub row: RowNumber,
}

/// One run in the index's row array, in two compact posting words.
#[derive(Clone, Copy, Debug)]
pub(super) struct Posting {
    /// Offset of the first matching row in the index.
    pub start: Half,
    /// Number of rows for this key.
    pub length: Half,
}

/// The ordered rows for each key, in one array of row ordinals.
#[derive(Debug)]
pub struct ColumnIndex {
    /// Dense indexes delimit each posting with two adjacent offsets.
    pub(super) offsets: Vec<RowNumber>,
    /// Sparse indexes store each posting's starting ordinal and length.
    pub(super) spans: FxHashMap<IndexKey, Posting>,
    /// Row ordinals in key order, stable within each posting.
    pub(super) rows: Vec<RowNumber>,
}

/// Working memory shared across index builds by one worker.
#[derive(Default, Debug)]
pub struct IndexSpare {
    /// Input keys retained after a fitting build.
    pub(super) keys: Vec<IndexKey>,
    /// Dense scatter cursor for every key.
    pub(super) fill: Vec<u32>,
    /// Sparse sorted key and source ordinal pairs.
    pub(super) order: Vec<KeyedRow>,
    /// Free row and offset buffers sharing one capacity budget.
    pub(super) buffers: Vec<Vec<RowNumber>>,
    /// Empty maps from earlier sparse indexes.
    pub(super) maps: Vec<FxHashMap<IndexKey, Posting>>,
    /// Total capacity in free row and offset buffers.
    pub(super) cells: usize,
}
