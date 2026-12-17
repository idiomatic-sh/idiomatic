//! Record spelling policy calls made by a typed reader.
use crate::subject::{
    ByteSlice, Count, KindBits, NameText, Offset, PlaceLookup, Symbol, SymbolTable, SymbolText,
    Symbols,
};
use instrumentation::Off;
use ryo_relations::cells::types::{Name, NamePlace};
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
        ryo_language::author::concepts::symbol_table::factory::new(
            crate::fixture_terms::new(Off),
            Off,
        )
        .intern_source(symbols, source, start, end)
    }
    fn commit_name(&self, symbols: &mut Symbols, source: ByteSlice<'_>, start: Count) -> Symbol {
        ryo_language::author::concepts::symbol_table::factory::new(
            crate::fixture_terms::new(Off),
            Off,
        )
        .commit_name(symbols, source, start)
    }
    fn clear_symbols(&self, symbols: &mut Symbols) {
        ryo_language::author::concepts::symbol_table::factory::new(
            crate::fixture_terms::new(Off),
            Off,
        )
        .clear_symbols(symbols);
    }

    fn intern_derived(
        &self,
        symbols: &mut Symbols,
        source: ByteSlice<'_>,
        text: NameText<'_>,
    ) -> Symbol {
        let _previous = self.0.fetch_add(1, Ordering::SeqCst);
        ryo_language::author::concepts::symbol_table::factory::new(
            crate::fixture_terms::new(Off),
            Off,
        )
        .intern_derived(symbols, source, text)
    }

    fn place_of(&self, name: Name, places: &[NamePlace], across: &Symbols) -> PlaceLookup {
        ryo_language::author::concepts::symbol_table::factory::new(
            crate::fixture_terms::new(Off),
            Off,
        )
        .place_of(name, places, across)
    }

    fn text_of<'a>(
        &self,
        symbols: &'a Symbols,
        source: ByteSlice<'a>,
        symbol: Symbol,
    ) -> SymbolText<'a> {
        ryo_language::author::concepts::symbol_table::factory::new(
            crate::fixture_terms::new(Off),
            Off,
        )
        .text_of(symbols, source, symbol)
    }

    fn vocabulary_symbol(
        &self,
        symbols: &mut Symbols,
        source: ByteSlice<'_>,
        number: KindBits,
        text: NameText<'_>,
    ) -> Symbol {
        ryo_language::author::concepts::symbol_table::factory::new(
            crate::fixture_terms::new(Off),
            Off,
        )
        .vocabulary_symbol(symbols, source, number, text)
    }
}
