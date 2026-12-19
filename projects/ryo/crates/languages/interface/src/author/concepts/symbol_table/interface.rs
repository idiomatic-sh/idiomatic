//! Contract for per-file symbol interning and place lookup.

use super::types::{PlaceLookup, SymbolText, Symbols};
use crate::author::types::ByteSlice;
use ryo_relations::{
    cells::types::{Name, NamePlace},
    terms::types::{Symbol, UnknownReason},
};
use ryo_table::table::types::{Count, NameText, Offset};
use ryo_tree::tree_read::types::KindBits;

/// Per-file symbol interning, derived spellings, vocabulary caching, and place resolution.
pub trait SymbolTableServicePort {
    /// Intern a checked span of the original source.
    fn intern_source(
        &self,
        symbols: &mut Symbols,
        source: ByteSlice<'_>,
        start: Offset,
        end: Offset,
    ) -> Symbol;
    /// Commit the staged suffix or discard it when a symbol already exists.
    /// Returns `Symbol::NO_SYMBOL` if the offset overlaps a published name or exceeds storage.
    fn commit_name(&self, symbols: &mut Symbols, source: ByteSlice<'_>, start: Count) -> Symbol;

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

    /// Resolve an absent spelling with the worker's selected term vocabulary.
    fn unknown_symbol(&self, reason: UnknownReason) -> Symbol;

    /// Interns and caches a language vocabulary spelling by its numeric `number`.
    fn vocabulary_symbol(
        &self,
        symbols: &mut Symbols,
        source: ByteSlice<'_>,
        number: KindBits,
        text: NameText<'_>,
    ) -> Symbol;
}
