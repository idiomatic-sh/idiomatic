//! Resolve handles in the checked vocabulary.
use crate::author::types::{FixedNames, FixedWord};
use ryo_symbols::lookup::types::TextId;

/// Helper operations called by language crates and macro expansions.
pub trait FixedServicePort {
    /// Returns the `TextId` of a language's fixed word (its place after the empty text).
    ///
    /// # Panics
    /// Panics when the provider supplies a handle outside its declared vocabulary.
    /// Such handles could otherwise refer to dynamically interned file text.
    fn fixed(&self, names: &FixedNames, word: FixedWord) -> TextId;
}
