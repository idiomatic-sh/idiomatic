//! Contract for clearing, accumulating, and interning structural keys.

use super::types::{
    InternedKey, KeyBatch, KeyStep, KeyWordPush, RetainedKeyIndex, StructuralKeySlot,
};
use ryo_table::table::types::{Count, Position};
use std::hash::Hash;

/// Manages a reusable per-file index of complete structural keys.
pub trait Keys {
    /// Empties all entries in `index` while preserving retained capacities.
    fn clear_keys<Class, Word>(&self, index: &mut RetainedKeyIndex<Class, Word>);

    /// Interns the accumulated scratch key for `at`, returning the first representative position.
    /// Returns `InternedKey::Refused` if storage was refused. Clear the index before building any further classes.
    /// Callers must withhold all classes from an incomplete pass.
    fn intern_key<Class, Word>(
        &self,
        index: &mut RetainedKeyIndex<Class, Word>,
        at: Position,
    ) -> InternedKey
    where
        Word: Hash + Eq + Clone;

    /// Appends one `word` to the key currently being built, reporting allocation failure as partial.
    fn push_key_word<Class, Word>(
        &self,
        index: &mut RetainedKeyIndex<Class, Word>,
        word: Word,
    ) -> KeyWordPush;
}

/// Classifies a dense sequence of structural keys in reverse position order.
pub trait KeyBatches: Keys {
    /// Reuse both buffers for one file. The callback may read classes of later positions
    /// and push words into the current key. Failure empties the published class list.
    fn classify<Word, Build>(
        &self,
        index: &mut RetainedKeyIndex<Position, Word>,
        classes: &mut Vec<StructuralKeySlot>,
        count: Count,
        build: Build,
    ) -> KeyBatch
    where
        Word: Hash + Eq + Clone,
        Build:
            FnMut(Position, &mut RetainedKeyIndex<Position, Word>, &[StructuralKeySlot]) -> KeyStep;
}
