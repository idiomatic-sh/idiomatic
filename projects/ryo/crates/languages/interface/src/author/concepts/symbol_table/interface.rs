//! Contract for per-file symbol interning and place lookup.

use super::types::{PlaceLookup, SymbolText, Symbols};
use crate::author::types::ByteSlice;
use ryo_relations::{Name, NamePlace, Symbol};
use ryo_table::NameText;
use ryo_tree::KindBits;

/// Per-file symbol interning, derived spellings, vocabulary caching, and place resolution.
pub trait SymbolTable {
    /// Empties the symbol table while retaining allocations for the next file.
    fn clear_symbols(&self, symbols: &mut Symbols);

    /// Interns a spelling not stored in the file's source bytes into the derived buffer.
    fn intern_derived(
        &self,
        symbols: &mut Symbols,
        source: ByteSlice<'_>,
        text: NameText<'_>,
    ) -> Symbol;

    /// Resolves where `name` stores its text among `places` or in `across`.
    fn place_of(&self, name: Name, places: &[NamePlace], across: &Symbols) -> PlaceLookup;

    /// Borrows the UTF-8 spelling of `symbol`, distinguishing missing bytes from non-UTF-8 bytes.
    fn text_of<'a>(
        &self,
        symbols: &'a Symbols,
        source: ByteSlice<'a>,
        symbol: Symbol,
    ) -> SymbolText<'a>;

    /// Interns and caches a language vocabulary spelling by its numeric `number`.
    fn vocabulary_symbol(
        &self,
        symbols: &mut Symbols,
        source: ByteSlice<'_>,
        number: KindBits,
        text: NameText<'_>,
    ) -> Symbol;
}

/// Intern one spelling per numbered element in the reader's reusable buffer.
pub(crate) trait TokenWordsServicePort {
    /// The returned slice borrows the filled buffer, including every omitted slot.
    fn collect_words<'s, 'out>(
        &self,
        symbols: &mut Symbols,
        source: ByteSlice<'_>,
        spellings: impl ExactSizeIterator<Item = Option<NameText<'s>>>,
        words: &'out mut Vec<Symbol>,
    ) -> &'out [Symbol];
}

/// Constructs the selected spelling worker from its bound inputs.
pub(crate) trait OpenWordsServicePort {
    /// The worker retained by the reader for all its visits.
    type Collector: TokenWordsServicePort;

    /// Consume the binding and initialize the worker.
    fn open(self) -> Self::Collector;
}

/// Spelling workers associated with the registration, indexed by the recorder lifetime.
pub(crate) trait TokenWordWorkers {
    /// The collector may borrow the worker's instruments for its whole lifetime.
    type Collector<'a>: TokenWordsServicePort
    where
        Self: 'a;
}
