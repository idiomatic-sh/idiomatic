//! Storage for a table row key.

use super::constants::INLINE;
use crate::table::types::CellWord;

/// Inline storage for common keys and an owned vector for wider rows.
#[derive(Clone, Debug)]
pub(super) enum Storage {
    /// Active prefix followed by unused inline words.
    Inline(u8, [CellWord; INLINE]),
    /// All words for a wide row key.
    Heap(Vec<CellWord>),
}

/// A row key holding up to four words inline.
#[derive(Clone, Debug)]
pub struct InlineKey(pub(super) Storage);
