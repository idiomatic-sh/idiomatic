//! Exercise collection using both the production and observing policies.
use super::interface::TokenWordsServicePort;
use super::types::TokenSpelling;
use crate::author::concepts::symbol_table::interface::SymbolTableServicePort;
use crate::author::concepts::symbol_table::types::{PlaceLookup, SymbolText, Symbols};
use crate::author::types::ByteSlice;
use instrumentation::Off;
use ryo_relations::cells::types::{Name, NamePlace};
use ryo_relations::terms::types::Symbol;
use ryo_table::table::types::{Count, NameText, Offset};
use ryo_tree::tree_read::types::KindBits;
use std::cell::RefCell;
/// Record exactly which spellings entered the selected worker's table.
#[derive(Clone, Copy)]
struct ObservedTable<'a>(&'a RefCell<Vec<String>>);

impl SymbolTableServicePort for ObservedTable<'_> {
    fn intern_source(
        &self,
        symbols: &mut Symbols,
        source: ByteSlice<'_>,
        start: Offset,
        end: Offset,
    ) -> Symbol {
        crate::author::concepts::symbol_table::factory::new(
            crate::author::service_test::terms::new(Off),
            Off,
        )
        .intern_source(symbols, source, start, end)
    }
    fn commit_name(&self, symbols: &mut Symbols, source: ByteSlice<'_>, start: Count) -> Symbol {
        crate::author::concepts::symbol_table::factory::new(
            crate::author::service_test::terms::new(Off),
            Off,
        )
        .commit_name(symbols, source, start)
    }
    fn clear_symbols(&self, symbols: &mut Symbols) {
        crate::author::concepts::symbol_table::factory::new(
            crate::author::service_test::terms::new(Off),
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
        self.0.borrow_mut().push(<&str>::from(text).to_owned());
        crate::author::concepts::symbol_table::factory::new(
            crate::author::service_test::terms::new(Off),
            Off,
        )
        .intern_derived(symbols, source, text)
    }

    fn place_of(&self, name: Name, places: &[NamePlace], across: &Symbols) -> PlaceLookup {
        crate::author::concepts::symbol_table::factory::new(
            crate::author::service_test::terms::new(Off),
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
        crate::author::concepts::symbol_table::factory::new(
            crate::author::service_test::terms::new(Off),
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
        crate::author::concepts::symbol_table::factory::new(
            crate::author::service_test::terms::new(Off),
            Off,
        )
        .vocabulary_symbol(symbols, source, number, text)
    }
}

#[test]
fn ordered_words_keep_empty_slots_and_reuse_existing_symbols_and_storage() {
    check(&super::factory::new(
        crate::author::concepts::symbol_table::factory::new(
            crate::author::service_test::terms::new(Off),
            Off,
        ),
        Off,
    ));
    let seen = RefCell::default();
    check(&super::factory::new(ObservedTable(&seen), Off));
    assert_eq!(seen.into_inner(), ["second", "first", "second"]);
}

fn check(worker: &impl TokenWordsServicePort) {
    let mut symbols = Symbols::default();
    let source = ByteSlice::from(&b"first"[..]);
    let first = crate::author::concepts::symbol_table::factory::new(
        crate::author::service_test::terms::new(Off),
        Off,
    )
    .intern_source(&mut symbols, source, Offset::from(0), Offset::from(5));
    let mut words = vec![first; 8];
    let buffer = words.as_ptr();
    let spellings = [
        Some(NameText::from("second")),
        None,
        Some(NameText::from("first")),
        Some(NameText::from("second")),
    ];
    let batch = worker.collect_words(
        &mut symbols,
        source,
        spellings.into_iter().map(TokenSpelling::from),
        &mut words,
    );
    let expected = [
        Symbol::from(1_u32),
        Symbol::NO_SYMBOL,
        Symbol::from(0_u32),
        Symbol::from(1_u32),
    ];
    assert_eq!(batch, expected);
    assert_eq!(batch.as_ptr(), buffer);
    let [second, omitted, original, again] = words.as_slice() else {
        panic!("expected four slots")
    };
    assert_eq!(*omitted, Symbol::NO_SYMBOL);
    assert_eq!(*original, first);
    assert_eq!(second, again);
    assert_eq!(
        crate::author::concepts::symbol_table::factory::new(
            crate::author::service_test::terms::new(Off),
            Off
        )
        .text_of(&symbols, source, *second),
        SymbolText::Text(NameText::from("second"))
    );
    assert_eq!(words.as_ptr(), buffer);
    assert_eq!(
        worker.collect_words(&mut symbols, source, std::iter::empty(), &mut words),
        &[]
    );
    assert_eq!(words.len(), 0);
}
