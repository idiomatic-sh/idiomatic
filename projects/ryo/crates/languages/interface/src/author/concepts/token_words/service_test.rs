//! Exercise collection using both the production and observing policies.
use super::interface::TokenWordsServicePort;
use super::types::{TokenWordBuffer, TokenWordSpelling};
use crate::author::concepts::symbol_table::interface::SymbolTableServicePort;
use crate::author::concepts::symbol_table::types::{PlaceLookup, SymbolText, Symbols};
use crate::author::types::ByteSlice;
use crate::author::types_test::author_fixture;
use crate::connection::concepts::manifest;
use crate::connection::concepts::manifest::interface::ManifestServicePort as _;
use instrumentation::Off;
use ryo_relations::cells::types::{Name, NamePlace};
use ryo_relations::terms::types::{Symbol, UnknownReason};
use ryo_table::table::types::{Count, NameText, Offset};
use ryo_tree::tree_read::types::KindBits;
use std::sync::RwLock;
/// Record exactly which spellings entered the selected worker's table.
#[derive(Clone, Copy)]
struct ObservedTable<'a>(&'a RwLock<Vec<String>>);

impl SymbolTableServicePort for ObservedTable<'_> {
    fn intern_source(
        &self,
        symbols: &mut Symbols,
        source: ByteSlice<'_>,
        start: Offset,
        end: Offset,
    ) -> Symbol {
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
        self.0
            .write()
            .expect("observations")
            .push(<&str>::from(text).to_owned());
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

#[test]
fn ordered_words_keep_empty_slots_and_reuse_existing_symbols_and_storage() {
    check(&super::factory::new(author_fixture::table(), Off));
    let seen = RwLock::default();
    let worker = super::factory::new(ObservedTable(&seen), Off);
    check(&worker);
    let manifests = manifest::factory::new(Off, worker.manifest_symbols());
    let mut symbols = Symbols::empty();
    let package = manifests.intern(&mut symbols, NameText::from("example/package"));
    assert_eq!(package, Symbol::from(0_u32));
    assert_eq!(
        seen.read().expect("observations").as_slice(),
        ["second", "first", "second", "example/package"]
    );
}

fn check(worker: &impl TokenWordsServicePort) {
    let mut symbols = Symbols::empty();
    let source = ByteSlice::from(&b"first"[..]);
    let first = author_fixture::table().intern_source(
        &mut symbols,
        source,
        Offset::from(0),
        Offset::from(5),
    );
    let mut words = TokenWordBuffer(vec![first; 8]);
    let buffer = words.0.as_ptr();
    let spellings = [
        TokenWordSpelling::Text(NameText::from("second")),
        TokenWordSpelling::Omitted,
        TokenWordSpelling::Text(NameText::from("first")),
        TokenWordSpelling::Text(NameText::from("second")),
    ];
    let batch = worker.collect_words(
        super::types::TokenWordSink {
            symbols: &mut symbols,
            words: &mut words,
        },
        source,
        spellings.into_iter(),
    );
    let expected = [
        Symbol::from(1_u32),
        Symbol::NO_SYMBOL,
        Symbol::from(0_u32),
        Symbol::from(1_u32),
    ];
    assert_eq!(batch, expected);
    assert_eq!(batch.as_ptr(), buffer);
    let [second, omitted, original, again] = words.0.as_slice() else {
        panic!("expected four slots")
    };
    assert_eq!(*omitted, Symbol::NO_SYMBOL);
    assert_eq!(*original, first);
    assert_eq!(second, again);
    assert_eq!(
        author_fixture::table().text_of(&symbols, source, *second),
        SymbolText::Text(NameText::from("second"))
    );
    assert_eq!(words.0.as_ptr(), buffer);
    assert_eq!(
        worker.collect_words(
            super::types::TokenWordSink {
                symbols: &mut symbols,
                words: &mut words,
            },
            source,
            std::iter::empty(),
        ),
        &[]
    );
    assert_eq!(words.0.len(), 0);
}
