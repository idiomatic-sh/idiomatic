//! Fixed-name publication.
use crate::author::schema::CheckedNames;
use ryo_symbols::lookup::types::FrozenDictionary;
/// The frozen base paired with its originating dictionary policy.
pub type FrozenVocabulary<D> = (FrozenDictionary, D);
/// Freeze the validated fixed spellings once for every reader of this registration.
pub trait AuthorServicePort {
    /// Policy used to freeze the base and open the readers' layers.
    type Dictionaries;
    /// Recorder type shared by the dictionary and registration policies.
    type Instruments;
    /// Reserve slot zero for empty text, then assign the names in declaration order.
    fn freeze(&self, names: CheckedNames<'_>) -> FrozenVocabulary<Self::Dictionaries>;
}
