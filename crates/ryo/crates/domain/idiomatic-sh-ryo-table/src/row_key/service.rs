//! Build and borrow row keys for ordered grouping.

use super::constants::INLINE;
use super::types::{InlineKey, Storage};
use crate::table::types::CellWord;
use core::{
    borrow::Borrow,
    hash::{Hash, Hasher},
};

/// Copies a key, allocating only for rows wider than the inline capacity.
#[must_use = "retain the row key to compare, hash or look up these cells"]
pub fn from_cells(cells: &[CellWord]) -> InlineKey {
    let mut inline = [CellWord::default(); INLINE];
    if let Some(prefix) = inline.get_mut(..cells.len()) {
        prefix.copy_from_slice(cells);
        InlineKey(Storage::Inline(
            u8::try_from(cells.len()).unwrap_or_default(),
            inline,
        ))
    } else {
        InlineKey(Storage::Heap(cells.to_vec()))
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
