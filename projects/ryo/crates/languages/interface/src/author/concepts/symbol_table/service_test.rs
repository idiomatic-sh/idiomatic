//! Unit tests for `SymbolTableService` interning, hashing, and closed-term lookups.
use super::interface::SymbolTableServicePort;
use super::service;
use super::service::SymbolFailure;
use crate::author::types_test::author_fixture;

use super::types::{PlaceLookup, SymbolStorage, SymbolText, Symbols, SymbolsEngine};
use crate::author::concepts::names::interface::NamesServicePort as _;

use crate::author::types::{ByteSlice, Bytes};
use instrumentation::Off;

use ryo_relations::cells::types::{FileId, Name, NamePlace, Origin, TextHash, WorkerNumber};
use ryo_relations::terms::interface::TermsServicePort as _;
use ryo_relations::terms::types::{DeclarationKind, Symbol, UnknownReason};
use ryo_table::table::types::{ByteSpan, Count, NameText, Offset};

/// Shared fixture source containing two occurrences of `main`.
const SOURCE_BYTES: &[u8] = b"mainmain";

#[test]
fn manifest_names_share_the_project_pool_and_never_reuse_another_projects_indices() {
    check(&author_fixture::table());
}
fn check(table: &impl SymbolTableServicePort) {
    assert_eq!(
        u32::from(table.unknown_symbol(UnknownReason::from(3_u8))),
        0xffff_0503
    );
    let spelling = NameText::from("local-package");
    let mut first = Symbols::default();
    let mut second = Symbols::default();
    let empty = ByteSlice::from(&[][..]);
    let existing = author_fixture::table().intern_derived(&mut first, empty, spelling);
    assert_eq!(table.intern_derived(&mut first, empty, spelling), existing);
    let other = table.intern_derived(&mut second, empty, NameText::from("another"));
    let added = table.intern_derived(&mut second, empty, spelling);
    assert_ne!(added, other);
    assert_eq!(table.intern_derived(&mut second, empty, spelling), added);
    assert_eq!(
        author_fixture::names().derived_of(&first).as_ref(),
        b"local-package"
    );
    assert_eq!(
        author_fixture::names().derived_of(&second).as_ref(),
        b"anotherlocal-package"
    );
}

#[test]
fn a_name_made_after_the_files_were_read_keeps_its_text_where_it_was_made() {
    let mut symbols = Symbols::default();
    let empty = ByteSlice::from(&[][..]);
    let made =
        author_fixture::table().intern_derived(&mut symbols, empty, NameText::from("crates/x"));
    let again =
        author_fixture::table().intern_derived(&mut symbols, empty, NameText::from("crates/x"));
    assert_eq!(made, again, "equal derived names share one symbol");
    let Ok(name) = service::name_made_across(&symbols, made) else {
        panic!("derived symbol should export across files");
    };
    assert_eq!(
        Ok(name),
        service::name_made_across(&symbols, again),
        "re-exporting the same symbol yields the same cross-file name"
    );
    let PlaceLookup::Found(place) = author_fixture::table().place_of(name, &[], &symbols) else {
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
        author_fixture::names()
            .derived_of(&symbols)
            .as_ref()
            .get(start..end),
        Some(b"crates/x".as_slice()),
        "cross-file derived slice should match the original text"
    );
}

#[test]
fn the_same_text_twice_is_one_symbol_and_nothing_is_copied() {
    let source = ByteSlice::from(SOURCE_BYTES);
    let mut symbols = Symbols::default();
    let first = super::factory::new(crate::author::types_test::fixture_terms::new(Off), Off)
        .intern_source(
            &mut symbols,
            source,
            Offset::from(0_u32),
            Offset::from(4_u32),
        );
    let again = super::factory::new(crate::author::types_test::fixture_terms::new(Off), Off)
        .intern_source(
            &mut symbols,
            source,
            Offset::from(4_u32),
            Offset::from(8_u32),
        );
    assert_eq!(first, again, "identical source slices share one symbol");
    assert_eq!(
        author_fixture::names().name_count(&symbols),
        Count::from(1_usize),
        "only one symbol should be allocated"
    );
    assert!(
        author_fixture::names()
            .derived_of(&symbols)
            .as_ref()
            .is_empty(),
        "source-interned names should not copy into derived bytes"
    );
    assert_eq!(
        author_fixture::table().text_of(&symbols, source, first),
        SymbolText::Text(NameText::from("main")),
        "source symbol should borrow its text"
    );
}

#[test]
fn a_derived_name_is_kept_beside_the_names_of_the_file() {
    let source = ByteSlice::from(SOURCE_BYTES);
    let mut symbols = Symbols::default();
    let read = super::factory::new(crate::author::types_test::fixture_terms::new(Off), Off)
        .intern_source(
            &mut symbols,
            source,
            Offset::from(0_u32),
            Offset::from(4_u32),
        );
    let made =
        author_fixture::table().intern_derived(&mut symbols, source, NameText::from("src/lib"));
    let again =
        author_fixture::table().intern_derived(&mut symbols, source, NameText::from("src/lib"));
    let same = author_fixture::table().intern_derived(&mut symbols, source, NameText::from("main"));
    assert_ne!(read, made, "distinct spellings get distinct symbols");
    assert_eq!(made, again, "repeated derived spelling reuses its symbol");
    assert_eq!(same, read, "derived lookup finds existing source spelling");
    assert_eq!(
        author_fixture::table().text_of(&symbols, source, made),
        SymbolText::Text(NameText::from("src/lib")),
        "derived symbol should read back its text"
    );
}

#[test]
fn a_name_leaves_its_file_as_a_place_and_a_made_name_as_a_copy() {
    let source = ByteSlice::from(SOURCE_BYTES);
    let mut symbols = Symbols::default();
    let read = super::factory::new(crate::author::types_test::fixture_terms::new(Off), Off)
        .intern_source(
            &mut symbols,
            source,
            Offset::from(0_u32),
            Offset::from(4_u32),
        );
    let made =
        author_fixture::table().intern_derived(&mut symbols, source, NameText::from("src/lib"));
    let mut arena = Bytes::default();
    let mut places = Vec::new();
    let Ok(out) = service::name_of(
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
    let Ok(copied) = service::name_of(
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
    let PlaceLookup::Found(source_place) = author_fixture::table().place_of(out, &places, &symbols)
    else {
        panic!("source name place should be found");
    };
    assert_eq!(source_place.origin, Origin::Source, "origin is source");
    assert_eq!(source_place.start, Offset::from(0_u32), "start matches");
    assert_eq!(source_place.end, Offset::from(4_u32), "end matches");
    let PlaceLookup::Found(derived_place) =
        author_fixture::table().place_of(copied, &places, &symbols)
    else {
        panic!("derived name place should be found");
    };
    assert_eq!(
        derived_place.origin,
        Origin::Derived(WorkerNumber::from(1_u32)),
        "origin records the worker"
    );
    assert_eq!(
        arena.as_ref(),
        b"src/lib",
        "only the derived name copies bytes into the worker arena"
    );
}

#[test]
fn two_texts_of_one_hash_in_one_file_are_two_symbols() {
    let mut engine = SymbolsEngine::default();
    let source = ByteSlice::from(b"leftright".as_slice());
    let hash = TextHash::from(7_u64);
    let left = service::insert_with_hash(
        &mut engine,
        source,
        ByteSlice::from(b"left".as_slice()),
        hash,
        SymbolStorage::Source,
        ByteSpan {
            start: Offset::from(0_u32),
            end: Offset::from(4_u32),
        },
    );
    let right = service::insert_with_hash(
        &mut engine,
        source,
        ByteSlice::from(b"right".as_slice()),
        hash,
        SymbolStorage::Source,
        ByteSpan {
            start: Offset::from(4_u32),
            end: Offset::from(9_u32),
        },
    );
    let left_again = service::insert_with_hash(
        &mut engine,
        source,
        ByteSlice::from(b"left".as_slice()),
        hash,
        SymbolStorage::Source,
        ByteSpan {
            start: Offset::from(0_u32),
            end: Offset::from(4_u32),
        },
    );
    assert_ne!(left, right, "colliding hash keeps distinct texts apart");
    assert_eq!(left, left_again, "exact bytes match existing symbol");
    assert_eq!(
        service::spelling(&engine, source, left),
        Ok(ByteSlice::from(b"left".as_slice())),
        "left bytes stay intact"
    );
    assert_eq!(
        service::spelling(&engine, source, right),
        Ok(ByteSlice::from(b"right".as_slice())),
        "right bytes stay intact"
    );
    let symbols = Symbols(engine);
    assert_eq!(
        service::lookup_with_hash(
            &symbols.0,
            source,
            ByteSlice::from(b"left".as_slice()),
            hash
        ),
        Ok(left),
        "lookup finds left"
    );
    assert_eq!(
        service::lookup_with_hash(
            &symbols.0,
            source,
            ByteSlice::from(b"right".as_slice()),
            hash
        ),
        Ok(right),
        "lookup finds right"
    );
    assert_eq!(
        service::lookup_with_hash(
            &symbols.0,
            source,
            ByteSlice::from(b"other".as_slice()),
            hash
        ),
        Err(SymbolFailure::Uninterned),
        "missing text with same hash returns none"
    );
    assert_eq!(
        author_fixture::names().name_count(&symbols),
        Count::from(2_usize),
        "exactly two symbols exist"
    );
}

#[test]
fn lookup_of_source_and_derived_names_does_not_add_a_name() {
    let source = ByteSlice::from(SOURCE_BYTES);
    let mut symbols = Symbols::default();
    let source_name = super::factory::new(crate::author::types_test::fixture_terms::new(Off), Off)
        .intern_source(
            &mut symbols,
            source,
            Offset::from(0_u32),
            Offset::from(4_u32),
        );
    let derived_name =
        author_fixture::table().intern_derived(&mut symbols, source, NameText::from("src/lib"));
    let before_names = author_fixture::names().name_count(&symbols);
    let before_bytes = author_fixture::names().derived_of(&symbols).as_ref().len();
    assert_eq!(
        service::lookup_with_hash(
            &symbols.0,
            source,
            ByteSlice::from(b"main".as_slice()),
            service::fingerprint(ByteSlice::from(b"main".as_slice())),
        ),
        Ok(source_name),
        "lookup finds source name"
    );
    assert_eq!(
        service::lookup_with_hash(
            &symbols.0,
            source,
            ByteSlice::from(b"src/lib".as_slice()),
            service::fingerprint(ByteSlice::from(b"src/lib".as_slice())),
        ),
        Ok(derived_name),
        "lookup finds derived name"
    );
    assert_eq!(
        service::lookup_with_hash(
            &symbols.0,
            source,
            ByteSlice::from(b"missing".as_slice()),
            service::fingerprint(ByteSlice::from(b"missing".as_slice())),
        ),
        Err(SymbolFailure::Uninterned),
        "missing lookup returns none"
    );
    assert_eq!(
        author_fixture::names().name_count(&symbols),
        before_names,
        "lookup does not add symbols"
    );
    assert_eq!(
        author_fixture::names().derived_of(&symbols).as_ref().len(),
        before_bytes,
        "lookup does not grow derived bytes"
    );
}

#[test]
fn lookup_of_term_text_returns_only_the_file_symbol() {
    let empty = ByteSlice::from(&[][..]);
    let mut symbols = Symbols::default();
    let dynamic =
        author_fixture::table().intern_derived(&mut symbols, empty, NameText::from("class"));
    let closed =
        crate::author::types_test::fixture_terms::new(Off).term_symbol(DeclarationKind::Class);
    let before_names = author_fixture::names().name_count(&symbols);
    let found = service::lookup_with_hash(
        &symbols.0,
        empty,
        ByteSlice::from(b"class".as_slice()),
        service::fingerprint(ByteSlice::from(b"class".as_slice())),
    );
    assert_ne!(
        dynamic, closed,
        "file symbol stays distinct from closed term"
    );
    assert_eq!(found, Ok(dynamic), "name index finds only file symbol");
    assert_eq!(
        author_fixture::table().text_of(&symbols, empty, closed),
        SymbolText::Text(NameText::from("class")),
        "closed term still reads back its spelling"
    );
    assert_eq!(
        author_fixture::names().name_count(&symbols),
        before_names,
        "name count stays unchanged"
    );
}

#[test]
fn intern_returns_no_symbol_for_invalid_or_out_of_bounds_ranges() {
    let source = ByteSlice::from(SOURCE_BYTES);
    let mut symbols = Symbols::default();
    let inverted = super::factory::new(crate::author::types_test::fixture_terms::new(Off), Off)
        .intern_source(
            &mut symbols,
            source,
            Offset::from(6_u32),
            Offset::from(2_u32),
        );
    let past_end = super::factory::new(crate::author::types_test::fixture_terms::new(Off), Off)
        .intern_source(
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
        author_fixture::names().name_count(&symbols),
        Count::from(0_usize),
        "invalid spans allocate no symbols"
    );
}

/// Export a retained name from a test fixture.
pub(crate) fn name_of(
    symbols: &Symbols,
    source: ByteSlice<'_>,
    symbol: Symbol,
    file: FileId,
    worker: WorkerNumber,
    arena: &mut Bytes,
    places: &mut Vec<NamePlace>,
) -> Result<Name, SymbolFailure> {
    service::name_of(symbols, source, symbol, file, worker, arena, places)
}
/// Resolve a retained spelling's hash for a completed syntax element.
pub(crate) fn hash_of_symbol(
    engine: &SymbolsEngine,
    symbol: Symbol,
) -> Result<TextHash, SymbolFailure> {
    service::hash_of_symbol(engine, symbol)
}

#[test]
fn commit_rejects_stale_and_inverted_offsets_without_changing_existing_symbols() {
    let table = author_fixture::table();
    let mut symbols = Symbols::default();
    let source = ByteSlice::from(&[][..]);
    assert_eq!(
        table.commit_name(&mut symbols, source, Count::from(1_usize)),
        Symbol::NO_SYMBOL
    );
    let first = table.intern_derived(&mut symbols, source, NameText::from("foo"));
    for start in [0_usize, 1, 4] {
        assert_eq!(
            table.commit_name(&mut symbols, source, Count::from(start)),
            Symbol::NO_SYMBOL
        );
    }
    let second = table.intern_derived(&mut symbols, source, NameText::from("bar"));
    assert_ne!(first, second);
    assert_eq!(
        table.text_of(&symbols, source, first),
        SymbolText::Text(NameText::from("foo"))
    );
    assert_eq!(
        author_fixture::names().derived_of(&symbols).as_ref(),
        b"foobar"
    );
    table.clear_symbols(&mut symbols);
    author_fixture::names().push_text(&mut symbols, NameText::from("ok"));
    let fresh = table.commit_name(&mut symbols, source, Count::from(0_usize));
    assert_eq!(
        table.text_of(&symbols, source, fresh),
        SymbolText::Text(NameText::from("ok"))
    );
}
