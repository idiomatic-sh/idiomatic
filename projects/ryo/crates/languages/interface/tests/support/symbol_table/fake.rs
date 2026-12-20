//! Record spelling policy calls made by a typed reader.
use crate::author_fixture;
use crate::subject::author::concepts::symbol_table::interface::SymbolTableServicePort as SymbolTable;
use crate::subject::author::concepts::symbol_table::types::{PlaceLookup, SymbolText, Symbols};
use crate::subject::author::types::ByteSlice;
use ryo_relations::cells::types::{Name, NamePlace};
use ryo_relations::terms::types::{Symbol, UnknownReason};
use ryo_table::table::types::{Count, NameText, Offset};
use ryo_tree::tree_read::types::KindBits;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
/// Observe the actual interning path selected by an external registrar.
#[derive(Clone)]
pub(crate) struct RecordingTable(pub(crate) Arc<AtomicUsize>);

impl SymbolTable for RecordingTable {
    fn intern_source(
        &self,
        symbols: &mut Symbols,
        source: ByteSlice<'_>,
        start: Offset,
        end: Offset,
    ) -> Symbol {
        let _previous = self.0.fetch_add(1, Ordering::SeqCst);
        author_fixture::table().intern_source(symbols, source, start, end)
    }
    fn commit_name(&self, symbols: &mut Symbols, source: ByteSlice<'_>, start: Count) -> Symbol {
        author_fixture::table().commit_name(symbols, source, start)
    }
    fn clear_symbols(&self, symbols: &mut Symbols) {
        author_fixture::table().clear_symbols(symbols);
    }

    fn intern_derived(
        &self,
        symbols: &mut Symbols,
        source: ByteSlice<'_>,
        text: NameText<'_>,
    ) -> Symbol {
        let _previous = self.0.fetch_add(1, Ordering::SeqCst);
        author_fixture::table().intern_derived(symbols, source, text)
    }

    fn place_of(&self, name: Name, places: &[NamePlace], across: &Symbols) -> PlaceLookup {
        author_fixture::table().place_of(name, places, across)
    }

    fn text_of<'a>(
        &self,
        symbols: &'a Symbols,
        source: ByteSlice<'a>,
        symbol: Symbol,
    ) -> SymbolText<'a> {
        author_fixture::table().text_of(symbols, source, symbol)
    }

    fn unknown_symbol(&self, reason: UnknownReason) -> Symbol {
        author_fixture::table().unknown_symbol(reason)
    }

    fn vocabulary_symbol(
        &self,
        symbols: &mut Symbols,
        source: ByteSlice<'_>,
        number: KindBits,
        text: NameText<'_>,
    ) -> Symbol {
        author_fixture::table().vocabulary_symbol(symbols, source, number, text)
    }
}
