//! Fixed-name publication.
use crate::author::schema::CheckedNames;
use ryo_symbols::lookup::types::FrozenDictionary;
/// Freeze the validated fixed spellings once for every reader of this registration.
pub trait FixedWordsServicePort {
    /// Reserve slot zero for empty text, then assign the names in declaration order.
    fn freeze(&self, names: CheckedNames<'_>) -> FrozenDictionary;
}
