//! Preserve a symbol slot for every element of one file.
use crate::author::concepts::symbol_table::types::{SymbolText, Symbols};
use crate::author::types::ByteSlice;
use ryo_relations::Symbol;

/// Interns the ordered words for one file, retaining slots for omitted spellings.
pub trait TokenWords: Send + Sync {
    /// Replace the reusable buffer with one symbol per spelling. Missing and invalid
    /// UTF-8 spellings each occupy one `NO_SYMBOL` slot, preserving element positions.
    fn collect_words<'s>(
        &self,
        symbols: &mut Symbols,
        source: ByteSlice<'_>,
        spellings: impl ExactSizeIterator<Item = SymbolText<'s>>,
        words: &mut Vec<Symbol>,
    );
}
