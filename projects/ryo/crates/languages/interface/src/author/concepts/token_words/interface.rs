//! Ordered spelling batches.
use super::types::TokenSpelling;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::ByteSlice;
use ryo_relations::terms::types::Symbol;
/// Intern one spelling per numbered element in the reader's reusable buffer.
pub trait TokenWordsServicePort {
    /// The returned slice borrows the filled buffer, including every omitted slot.
    fn collect_words<'s, 'out>(
        &self,
        symbols: &mut Symbols,
        source: ByteSlice<'_>,
        spellings: impl ExactSizeIterator<Item = TokenSpelling<'s>>,
        words: &'out mut Vec<Symbol>,
    ) -> &'out [Symbol];
}
