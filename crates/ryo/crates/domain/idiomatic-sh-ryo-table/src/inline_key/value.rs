//! Row keys borrowing the same sequence that equality and hashing observe.

use super::constants::INLINE;
use crate::tables::types::CellWord;
use core::{
    borrow::Borrow,
    hash::{Hash, Hasher},
};

/// Inline storage for common keys and an owned vector for wider rows.
#[derive(Clone, Debug)]
enum Storage {
    /// Active prefix followed by unused inline words.
    Inline(u8, [CellWord; INLINE]),
    /// All words for a wide row key.
    Heap(Vec<CellWord>),
}

/// A row key holding up to four words inline.
#[derive(Clone, Debug)]
pub struct InlineKey(Storage);

impl InlineKey {
    /// Copies a key, allocating only for rows wider than the inline capacity.
    #[must_use]
    pub fn of(cells: &[CellWord]) -> Self {
        let mut inline = [CellWord::default(); INLINE];
        if let Some(prefix) = inline.get_mut(..cells.len()) {
            prefix.copy_from_slice(cells);
            Self(Storage::Inline(
                u8::try_from(cells.len()).unwrap_or_default(),
                inline,
            ))
        } else {
            Self(Storage::Heap(cells.to_vec()))
        }
    }
}

impl Borrow<[CellWord]> for InlineKey {
    fn borrow(&self) -> &[CellWord] {
        match &self.0 {
            Storage::Inline(len, words) => words.get(..usize::from(*len)).unwrap_or_default(),
            Storage::Heap(words) => words,
        }
    }
}

impl PartialEq for InlineKey {
    fn eq(&self, other: &Self) -> bool {
        <Self as Borrow<[CellWord]>>::borrow(self) == <Self as Borrow<[CellWord]>>::borrow(other)
    }
}

impl Eq for InlineKey {}

impl Hash for InlineKey {
    fn hash<H>(&self, state: &mut H)
    where
        H: Hasher,
    {
        <Self as Borrow<[CellWord]>>::borrow(self).hash(state);
    }
}
