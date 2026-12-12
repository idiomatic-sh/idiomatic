//! Storage for a table row key.

use super::constants::INLINE;
use crate::table::types::CellWord;

/// The number of occupied words in a four-word inline key.
#[derive(Clone, Copy)]
pub(super) struct InlineLength(pub u8);

/// Inline storage for common keys and an owned vector for wider rows.
#[derive(Clone, Debug)]
pub(super) enum Storage {
    /// Active prefix followed by unused inline words.
    Inline(InlineLength, [CellWord; INLINE]),
    /// All words for a wide row key.
    Heap(Vec<CellWord>),
}

/// A row key holding up to four words inline.
#[derive(Clone, Debug)]
pub struct InlineKey(Storage);

impl From<Storage> for InlineKey {
    fn from(storage: Storage) -> Self {
        Self(storage)
    }
}

impl AsRef<Storage> for InlineKey {
    fn as_ref(&self) -> &Storage {
        &self.0
    }
}

/// Work performed on collections of row keys.
#[derive(strum::IntoStaticStr)]
pub(super) enum GroupingPoint {
    /// Group keys and retain first occurrences.
    #[strum(serialize = "table.row_key.first_rows")]
    FirstRows,
}
