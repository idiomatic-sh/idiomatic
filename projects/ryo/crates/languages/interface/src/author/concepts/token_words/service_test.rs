//! Captured spellings, absent text and token-buffer reuse.
use super::interface::TokenWords as _;
use super::service::TokenWordsService;
use crate::author::concepts::symbol_table::interface::SymbolTable as _;
use crate::author::concepts::symbol_table::service::{SymbolTableService, intern};
use crate::author::concepts::symbol_table::types::{SymbolText, Symbols};
use crate::author::types::ByteSlice;
use ryo_table::{NameText, Offset};

#[test]
fn ordered_words_keep_empty_slots_and_reuse_existing_symbols_and_storage() {
    let mut symbols = Symbols::default();
    let source = ByteSlice::from(&b"first"[..]);
    let first = intern(&mut symbols, source, Offset::from(0), Offset::from(5));
    let mut words = vec![first; 8];
    let buffer = words.as_ptr();
    let spellings = [
        SymbolText::Text(NameText::from("second")),
        SymbolText::NoBytes,
        SymbolText::NotUtf8,
        SymbolText::Text(NameText::from("first")),
        SymbolText::Text(NameText::from("second")),
    ];
    let worker = TokenWordsService::new(
        instrumentation::Off,
        crate::author::concepts::symbol_table::service::DerivedSymbolService::new(
            SymbolTableService,
            instrumentation::Off,
        ),
    );
    worker.collect_words(&mut symbols, source, spellings.into_iter(), &mut words);
    let [second, omitted, invalid, original, again] = words.as_slice() else {
        panic!("expected five slots")
    };
    assert_eq!(*omitted, ryo_relations::NO_SYMBOL);
    assert_eq!(*invalid, ryo_relations::NO_SYMBOL);
    assert_eq!(*original, first);
    assert_eq!(second, again);
    assert_eq!(
        SymbolTableService.text_of(&symbols, source, *second),
        SymbolText::Text(NameText::from("second"))
    );
    assert_eq!(words.as_ptr(), buffer);
    worker.collect_words(&mut symbols, source, std::iter::empty(), &mut words);
    assert_eq!(words.len(), 0);
}
