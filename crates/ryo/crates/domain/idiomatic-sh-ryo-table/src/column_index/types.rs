//! Index key type.

pub use super::index_key::value::IndexKey;

use crate::tables::types::{Half, RowNumber};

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
