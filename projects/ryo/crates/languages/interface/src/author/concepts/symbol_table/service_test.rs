//! Unit tests for `SymbolTableService` interning, hashing, and closed-term lookups.
use super::interface::{SymbolTable, TokenWordsServicePort};
use super::service;
use super::service::{SymbolTableService, bytes_of};
use super::types::{PlaceLookup, SymbolStorage, SymbolText, Symbols, SymbolsEngine};
use crate::author::concepts::names::interface::Names as _;
use crate::author::concepts::names::service as names;
use crate::author::concepts::names::service::NamesService;
use crate::author::concepts::symbol_table::service::TokenWordsService;
use crate::author::types::{ByteSlice, Bytes};
use instrumentation::Off;
use ryo_relations::TermsService;
use ryo_relations::cells::types::{FileId, Name, NamePlace, Origin, TextHash, WorkerNumber};
use ryo_relations::terms::interface::TermsServicePort as _;
use ryo_relations::terms::types::{DeclarationKind, Symbol};
use ryo_table::table::types::{ByteSpan, Count, NameText, Offset};
use ryo_tree::tree_read::types::KindBits;
use std::cell::RefCell;

/// Shared fixture source containing two occurrences of `main`.
const SOURCE_BYTES: &[u8] = b"mainmain";

#[test]
fn manifest_names_share_the_project_pool_and_never_reuse_another_projects_indices() {
    let spelling = NameText::from("local-package");
    let mut first = Symbols::default();
    let mut second = Symbols::default();
    let empty = ByteSlice::from(&[][..]);
    let existing = SymbolTableService.intern_derived(&mut first, empty, spelling);
    assert_eq!(first.intern_manifest(spelling), existing);
    let other = second.intern_manifest(NameText::from("another"));
    let added = second.intern_manifest(spelling);
    assert_ne!(added, other);
    assert_eq!(second.intern_manifest(spelling), added);
    assert_eq!(
        <&[u8]>::from(NamesService.derived_of(&first).as_slice()),
        b"local-package"
    );
    assert_eq!(
        <&[u8]>::from(NamesService.derived_of(&second).as_slice()),
        b"anotherlocal-package"
    );
}

#[test]
fn a_name_made_after_the_files_were_read_keeps_its_text_where_it_was_made() {
    let mut symbols = Symbols::default();
    let empty = ByteSlice::from(&[][..]);
    let made = SymbolTableService.intern_derived(&mut symbols, empty, NameText::from("crates/x"));
    let again = SymbolTableService.intern_derived(&mut symbols, empty, NameText::from("crates/x"));
    assert_eq!(made, again, "equal derived names share one symbol");
    let Some(name) = service::name_made_across(&symbols, made) else {
        panic!("derived symbol should export across files");
    };
    assert_eq!(
        Some(name),
        service::name_made_across(&symbols, again),
        "re-exporting the same symbol yields the same cross-file name"
    );
    let PlaceLookup::Found(place) = SymbolTableService.place_of(name, &[], &symbols) else {
        panic!("cross-file derived name should resolve to a place");
    };
    assert_eq!(
        place.origin,
        Origin::Derived(WorkerNumber::CROSS_FILE),
        "cross-file origin should be CROSS_FILE"
    );
    let start = usize::try_from(u32::from(place.start)).unwrap_or(usize::MAX);
    let end = usize::try_from(u32::from(place.end)).unwrap_or(usize::MAX);
    assert_eq!(
        <&[u8]>::from(NamesService.derived_of(&symbols).as_slice()).get(start..end),
        Some(b"crates/x".as_slice()),
        "cross-file derived slice should match the original text"
    );
}

#[test]
fn the_same_text_twice_is_one_symbol_and_nothing_is_copied() {
    let source = ByteSlice::from(SOURCE_BYTES);
    let mut symbols = Symbols::default();
    let first = service::intern(
        &mut symbols,
        source,
        Offset::from(0_u32),
        Offset::from(4_u32),
    );
    let again = service::intern(
        &mut symbols,
        source,
        Offset::from(4_u32),
        Offset::from(8_u32),
    );
    assert_eq!(first, again, "identical source slices share one symbol");
    assert_eq!(
        NamesService.name_count(&symbols),
        Count::from(1_usize),
        "only one symbol should be allocated"
    );
    assert!(
        <&[u8]>::from(NamesService.derived_of(&symbols).as_slice()).is_empty(),
        "source-interned names should not copy into derived bytes"
    );
    assert_eq!(
        SymbolTableService.text_of(&symbols, source, first),
        SymbolText::Text(NameText::from("main")),
        "source symbol should borrow its text"
    );
}

#[test]
fn a_derived_name_is_kept_beside_the_names_of_the_file() {
    let source = ByteSlice::from(SOURCE_BYTES);
    let mut symbols = Symbols::default();
    let read = service::intern(
        &mut symbols,
        source,
        Offset::from(0_u32),
        Offset::from(4_u32),
    );
    let made = SymbolTableService.intern_derived(&mut symbols, source, NameText::from("src/lib"));
    let again = SymbolTableService.intern_derived(&mut symbols, source, NameText::from("src/lib"));
    let same = SymbolTableService.intern_derived(&mut symbols, source, NameText::from("main"));
    assert_ne!(read, made, "distinct spellings get distinct symbols");
    assert_eq!(made, again, "repeated derived spelling reuses its symbol");
    assert_eq!(same, read, "derived lookup finds existing source spelling");
    assert_eq!(
        SymbolTableService.text_of(&symbols, source, made),
        SymbolText::Text(NameText::from("src/lib")),
        "derived symbol should read back its text"
    );
}

#[test]
fn a_name_leaves_its_file_as_a_place_and_a_made_name_as_a_copy() {
    let source = ByteSlice::from(SOURCE_BYTES);
    let mut symbols = Symbols::default();
    let read = service::intern(
        &mut symbols,
        source,
        Offset::from(0_u32),
        Offset::from(4_u32),
    );
    let made = SymbolTableService.intern_derived(&mut symbols, source, NameText::from("src/lib"));
    let mut arena = Bytes::default();
    let mut places = Vec::new();
    let Some(out) = names::name_of(
        &symbols,
        source,
        read,
        FileId::from(2_u32),
        WorkerNumber::from(1_u32),
        &mut arena,
        &mut places,
    ) else {
        panic!("source symbol should leave the file");
    };
    let Some(copied) = names::name_of(
        &symbols,
        source,
        made,
        FileId::from(2_u32),
        WorkerNumber::from(1_u32),
        &mut arena,
        &mut places,
    ) else {
        panic!("derived symbol should leave the file");
    };
    let PlaceLookup::Found(source_place) = SymbolTableService.place_of(out, &places, &symbols)
    else {
        panic!("source name place should be found");
    };
    assert_eq!(source_place.origin, Origin::Source, "origin is source");
    assert_eq!(source_place.start, Offset::from(0_u32), "start matches");
    assert_eq!(source_place.end, Offset::from(4_u32), "end matches");
    let PlaceLookup::Found(derived_place) = SymbolTableService.place_of(copied, &places, &symbols)
    else {
        panic!("derived name place should be found");
    };
    assert_eq!(
        derived_place.origin,
        Origin::Derived(WorkerNumber::from(1_u32)),
        "origin records the worker"
    );
    assert_eq!(
        <&[u8]>::from(arena.as_slice()),
        b"src/lib",
        "only the derived name copies bytes into the worker arena"
    );
}

#[test]
fn two_texts_of_one_hash_in_one_file_are_two_symbols() {
    let mut engine = SymbolsEngine::default();
    let source = ByteSlice::from(b"leftright".as_slice());
    let hash = TextHash::from(7_u64);
    let left = service::find_or_add_hashed(
        &mut engine,
        source,
        ByteSlice::from(b"left".as_slice()),
        hash,
        SymbolStorage::Source,
        |_| ByteSpan {
            start: Offset::from(0_u32),
            end: Offset::from(4_u32),
        },
    );
    let right = service::find_or_add_hashed(
        &mut engine,
        source,
        ByteSlice::from(b"right".as_slice()),
        hash,
        SymbolStorage::Source,
        |_| ByteSpan {
            start: Offset::from(4_u32),
            end: Offset::from(9_u32),
        },
    );
    let left_again = service::find_or_add_hashed(
        &mut engine,
        source,
        ByteSlice::from(b"left".as_slice()),
        hash,
        SymbolStorage::Source,
        |_| ByteSpan {
            start: Offset::from(0_u32),
            end: Offset::from(4_u32),
        },
    );
    assert_ne!(left, right, "colliding hash keeps distinct texts apart");
    assert_eq!(left, left_again, "exact bytes match existing symbol");
    assert_eq!(
        bytes_of(&engine, source, left),
        Some(ByteSlice::from(b"left".as_slice())),
        "left bytes stay intact"
    );
    assert_eq!(
        bytes_of(&engine, source, right),
        Some(ByteSlice::from(b"right".as_slice())),
        "right bytes stay intact"
    );
    let symbols = Symbols::from_engine(engine);
    assert_eq!(
        service::find_hashed_in(
            symbols.engine(),
            source,
            ByteSlice::from(b"left".as_slice()),
            hash
        ),
        Some(left),
        "lookup finds left"
    );
    assert_eq!(
        service::find_hashed_in(
            symbols.engine(),
            source,
            ByteSlice::from(b"right".as_slice()),
            hash
        ),
        Some(right),
        "lookup finds right"
    );
    assert_eq!(
        service::find_hashed_in(
            symbols.engine(),
            source,
            ByteSlice::from(b"other".as_slice()),
            hash
        ),
        None,
        "missing text with same hash returns none"
    );
    assert_eq!(
        NamesService.name_count(&symbols),
        Count::from(2_usize),
        "exactly two symbols exist"
    );
}

#[test]
fn lookup_of_source_and_derived_names_does_not_add_a_name() {
    let source = ByteSlice::from(SOURCE_BYTES);
    let mut symbols = Symbols::default();
    let source_name = service::intern(
        &mut symbols,
        source,
        Offset::from(0_u32),
        Offset::from(4_u32),
    );
    let derived_name =
        SymbolTableService.intern_derived(&mut symbols, source, NameText::from("src/lib"));
    let before_names = NamesService.name_count(&symbols);
    let before_bytes = <&[u8]>::from(NamesService.derived_of(&symbols).as_slice()).len();
    assert_eq!(
        service::find_hashed_in(
            symbols.engine(),
            source,
            ByteSlice::from(b"main".as_slice()),
            service::hash_of(ByteSlice::from(b"main".as_slice())),
        ),
        Some(source_name),
        "lookup finds source name"
    );
    assert_eq!(
        service::find_hashed_in(
            symbols.engine(),
            source,
            ByteSlice::from(b"src/lib".as_slice()),
            service::hash_of(ByteSlice::from(b"src/lib".as_slice())),
        ),
        Some(derived_name),
        "lookup finds derived name"
    );
    assert_eq!(
        service::find_hashed_in(
            symbols.engine(),
            source,
            ByteSlice::from(b"missing".as_slice()),
            service::hash_of(ByteSlice::from(b"missing".as_slice())),
        ),
        None,
        "missing lookup returns none"
    );
    assert_eq!(
        NamesService.name_count(&symbols),
        before_names,
        "lookup does not add symbols"
    );
    assert_eq!(
        <&[u8]>::from(NamesService.derived_of(&symbols).as_slice()).len(),
        before_bytes,
        "lookup does not grow derived bytes"
    );
}

#[test]
fn lookup_of_term_text_returns_only_the_file_symbol() {
    let empty = ByteSlice::from(&[][..]);
    let mut symbols = Symbols::default();
    let dynamic = SymbolTableService.intern_derived(&mut symbols, empty, NameText::from("class"));
    let closed = TermsService.term_symbol(DeclarationKind::Class);
    let before_names = NamesService.name_count(&symbols);
    let found = service::find_hashed_in(
        symbols.engine(),
        empty,
        ByteSlice::from(b"class".as_slice()),
        service::hash_of(ByteSlice::from(b"class".as_slice())),
    );
    assert_ne!(
        dynamic, closed,
        "file symbol stays distinct from closed term"
    );
    assert_eq!(found, Some(dynamic), "name index finds only file symbol");
    assert_eq!(
        SymbolTableService.text_of(&symbols, empty, closed),
        SymbolText::Text(NameText::from("class")),
        "closed term still reads back its spelling"
    );
    assert_eq!(
        NamesService.name_count(&symbols),
        before_names,
        "name count stays unchanged"
    );
}

#[test]
fn intern_returns_no_symbol_for_invalid_or_out_of_bounds_ranges() {
    let source = ByteSlice::from(SOURCE_BYTES);
    let mut symbols = Symbols::default();
    let inverted = service::intern(
        &mut symbols,
        source,
        Offset::from(6_u32),
        Offset::from(2_u32),
    );
    let past_end = service::intern(
        &mut symbols,
        source,
        Offset::from(0_u32),
        Offset::from(99_u32),
    );
    assert_eq!(inverted, Symbol::NO_SYMBOL, "start > end returns NO_SYMBOL");
    assert_eq!(
        past_end,
        Symbol::NO_SYMBOL,
        "end > source.len() returns NO_SYMBOL"
    );
    assert_eq!(
        NamesService.name_count(&symbols),
        Count::from(0_usize),
        "invalid spans allocate no symbols"
    );
}

/// Record exactly which spellings entered the selected worker's table.
struct ObservedTable<'a>(&'a RefCell<Vec<String>>);

impl SymbolTable for ObservedTable<'_> {
    fn clear_symbols(&self, symbols: &mut Symbols) {
        SymbolTableService.clear_symbols(symbols);
    }

    fn intern_derived(
        &self,
        symbols: &mut Symbols,
        source: ByteSlice<'_>,
        text: NameText<'_>,
    ) -> Symbol {
        self.0.borrow_mut().push(<&str>::from(text).to_owned());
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

#[test]
fn ordered_words_keep_empty_slots_and_reuse_existing_symbols_and_storage() {
    check_table(&SymbolTableService);
    let seen = RefCell::default();
    check_table(&ObservedTable(&seen));
    assert_eq!(seen.into_inner(), ["second", "first", "second"]);
}

fn check_table(table: &impl SymbolTable) {
    check(&super::factory::new::<_, _, TokenWordsService<'_, _, _>>(
        table, &Off,
    ));
}

fn check(worker: &impl TokenWordsServicePort) {
    let mut symbols = Symbols::default();
    let source = ByteSlice::from(&b"first"[..]);
    let first = service::intern(&mut symbols, source, Offset::from(0), Offset::from(5));
    let mut words = vec![first; 8];
    let buffer = words.as_ptr();
    let spellings = [
        Some(NameText::from("second")),
        None,
        Some(NameText::from("first")),
        Some(NameText::from("second")),
    ];
    let batch = worker.collect_words(&mut symbols, source, spellings.into_iter(), &mut words);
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
        SymbolTableService.text_of(&symbols, source, *second),
        SymbolText::Text(NameText::from("second"))
    );
    assert_eq!(words.as_ptr(), buffer);
    assert_eq!(
        worker.collect_words(&mut symbols, source, std::iter::empty(), &mut words),
        &[]
    );
    assert_eq!(words.len(), 0);
}
