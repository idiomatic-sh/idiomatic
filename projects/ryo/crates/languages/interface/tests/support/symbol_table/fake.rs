//! Record spelling policy calls made by a typed reader.
use crate::subject::{
    ByteSlice, KindBits, NameText, PlaceLookup, Symbol, SymbolTable, SymbolTableService,
    SymbolText, Symbols,
};
use ryo_relations::cells::types::{Name, NamePlace};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
/// Observe the actual interning path selected by an external registrar.
#[derive(Clone)]
pub(crate) struct RecordingTable(pub(crate) Arc<AtomicUsize>);

impl SymbolTable for RecordingTable {
    fn clear_symbols(&self, symbols: &mut Symbols) {
        SymbolTableService.clear_symbols(symbols);
    }

    fn intern_derived(
        &self,
        symbols: &mut Symbols,
        source: ByteSlice<'_>,
        text: NameText<'_>,
    ) -> Symbol {
        let _previous = self.0.fetch_add(1, Ordering::SeqCst);
        SymbolTableService.intern_derived(symbols, source, text)
    }

    fn place_of(&self, name: Name, places: &[NamePlace], across: &Symbols) -> PlaceLookup {
        SymbolTableService.place_of(name, places, across)
    }

    fn text_of<'a>(
        &self,
        symbols: &'a Symbols,
        source: ByteSlice<'a>,
        symbol: Symbol,
    ) -> SymbolText<'a> {
        SymbolTableService.text_of(symbols, source, symbol)
    }

    fn vocabulary_symbol(
        &self,
        symbols: &mut Symbols,
        source: ByteSlice<'_>,
        number: KindBits,
        text: NameText<'_>,
    ) -> Symbol {
        SymbolTableService.vocabulary_symbol(symbols, source, number, text)
    }
}
