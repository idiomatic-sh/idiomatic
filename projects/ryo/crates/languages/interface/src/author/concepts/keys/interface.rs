//! Contract for clearing, accumulating, and interning structural keys.

use super::types::{KeyWordPush, RetainedKeyIndex};
use ryo_table::Position;
use std::hash::Hash;

/// Manages a reusable per-file index of complete structural keys.
pub trait Keys {
    /// Empties all entries in `index` while preserving retained capacities.
    fn clear_keys<Class, Word>(&self, index: &mut RetainedKeyIndex<Class, Word>);

    /// Interns the accumulated scratch key for `at`, returning the first representative position.
    fn intern_key<Class, Word>(
        &self,
        index: &mut RetainedKeyIndex<Class, Word>,
        at: Position,
    ) -> Position
    where
        Word: Hash + Eq + Clone;

    /// Appends one `word` to the key currently being built, reporting allocation failure as partial.
    fn push_key_word<Class, Word>(
        &self,
        index: &mut RetainedKeyIndex<Class, Word>,
        word: Word,
    ) -> KeyWordPush;
}
