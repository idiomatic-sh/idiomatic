//! Storage for a table row key.

use super::constants::INLINE;
use crate::table::types::{CellWord, RowBuffer};

/// Reusable ordering and output buffers for [`super::interface::RowKeyServicePort::first_rows`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroupingBuffers {
    /// Reusable sorted row permutation.
    pub order: RowBuffer,
    /// Reusable first-occurrence winners in source order.
    pub kept: RowBuffer,
}

impl GroupingBuffers {
    /// Initialize empty grouping buffers.
    #[must_use = "use the allocated buffer pair across grouping calls"]
    pub const fn empty() -> Self {
        Self {
            order: RowBuffer::empty(),
            kept: RowBuffer::empty(),
        }
    }
}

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
pub struct InlineKey(pub(super) Storage);

/// Work performed on collections of row keys.
#[derive(strum::IntoStaticStr)]
pub(super) enum GroupingPoint {
    /// Group keys and retain first occurrences.
    #[strum(serialize = "table.row_key.first_rows")]
    FirstRows,
}
