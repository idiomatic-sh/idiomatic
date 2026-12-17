//! Resolve handles in the checked vocabulary.
use crate::author::types::{FixedNames, FixedWord};
use ryo_symbols::lookup::types::TextId;

/// Helper operations called by language crates and macro expansions.
pub trait FixedServicePort {
    /// Returns the `TextId` of a language's fixed word (its place after the empty text).
    fn fixed(&self, names: &FixedNames, word: FixedWord) -> TextId;
}
