//! Contract for clearing, accumulating, and interning structural keys.

use super::types::{InternedKey, KeyTextSymbol, KeyWordPush, RetainedKeyIndex, ShapeWord};
use ryo_table::table::types::{NameText, Position};
use std::hash::Hash;

/// Manages a reusable per-file index of complete structural keys.
pub trait KeysServicePort {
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

    /// Interns `text` locally inside `index`, returning a pass-scoped `Symbol` without touching the shared dictionary.
    fn intern_key_text<Class, Word>(
        &self,
        index: &mut RetainedKeyIndex<Class, Word>,
        text: NameText<'_>,
    ) -> KeyTextSymbol;

    /// Appends one `word` to the key currently being built, reporting allocation failure as partial.
    fn push_key_word<Class, Word>(
        &self,
        index: &mut RetainedKeyIndex<Class, Word>,
        word: Word,
    ) -> KeyWordPush;

    /// Clears `index` and parks it on this service so the next file reuses its retained capacities.
    fn recycle_shape_keys(&self, index: RetainedKeyIndex<Position, ShapeWord>);

    /// Takes a previously cleared shape-key index from this service, or returns a fresh empty one.
    fn take_shape_keys(&self) -> RetainedKeyIndex<Position, ShapeWord>;
}
