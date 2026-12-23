//! Unit tests for `Symbols` storage ownership across interleaved source, derived, and cross-file pools.
use super::interface::SymbolTableServicePort as _;
use super::service;
use super::types::{NoteWord, PlaceLookup, SymbolText, Symbols};
use crate::author::concepts::names::interface::NamesServicePort as _;
use crate::author::types_test::author_fixture;
use instrumentation::Off;

use crate::author::types::{ByteSlice, Bytes};
use ryo_relations::cells::types::{FileId, Name, Origin, PlaceNumber, WorkerNumber};
use ryo_relations::terms::types::Symbol;
use ryo_table::table::types::{CellWord, Count, NameText, Offset};

#[test]
fn interleaved_source_and_derived_names_keep_text_and_retention() {
    let source = ByteSlice::from(b"x.Z".as_slice());
    let mut symbols = Symbols::default();
    let derived =
        author_fixture::table().intern_derived(&mut symbols, source, NameText::from("x.A"));
    let original = super::factory::new(crate::author::types_test::fixture_terms::new(Off), Off)
        .intern_source(
            &mut symbols,
            source,
            Offset::from(0_u32),
            Offset::from(3_u32),
        );
    assert_eq!(
        author_fixture::table().text_of(&symbols, source, derived),
        SymbolText::Text(NameText::from("x.A")),
        "derived text stays intact"
    );
    assert_eq!(
        author_fixture::table().text_of(&symbols, source, original),
        SymbolText::Text(NameText::from("x.Z")),
        "source text stays intact"
    );
    let mut arena = Bytes::default();
    let mut places = Vec::new();
    let Ok(retained) = service::name_of(
        &symbols,
        source,
        derived,
        FileId::from(0_u32),
        WorkerNumber::from(0_u32),
        &mut arena,
        &mut places,
    ) else {
        panic!("derived name remains retainable");
    };
    let retained_hash = retained.hash;
    assert_eq!(
        retained_hash,
        service::fingerprint(ByteSlice::from(b"x.A".as_slice())),
        "retained hash matches"
    );
    assert_eq!(arena.as_ref(), b"x.A", "arena holds derived bytes");
    let PlaceLookup::Found(derived_place) =
        author_fixture::table().place_of(retained, &places, &symbols)
    else {
        panic!("derived place should resolve");
    };
    assert_eq!(
        derived_place.origin,
        Origin::Derived(WorkerNumber::from(0_u32)),
        "origin is worker derived"
    );
    let Ok(retained_source) = service::name_of(
        &symbols,
        source,
        original,
        FileId::from(0_u32),
        WorkerNumber::from(0_u32),
        &mut arena,
        &mut places,
    ) else {
        panic!("source name remains retainable");
    };
    let PlaceLookup::Found(source_place) =
        author_fixture::table().place_of(retained_source, &places, &symbols)
    else {
        panic!("source place should resolve");
    };
    assert_eq!(source_place.origin, Origin::Source, "origin is source");
    assert_eq!(
        arena.as_ref(),
        b"x.A",
        "source retention does not copy bytes"
    );
}

#[test]
fn a_source_alias_does_not_reclassify_existing_derived_storage() {
    let source = ByteSlice::from(b"x.A".as_slice());
    let mut symbols = Symbols::default();
    let prefix =
        author_fixture::table().intern_derived(&mut symbols, source, NameText::from("prefix"));
    let derived =
        author_fixture::table().intern_derived(&mut symbols, source, NameText::from("x.A"));
    let alias = super::factory::new(crate::author::types_test::fixture_terms::new(Off), Off)
        .intern_source(
            &mut symbols,
            source,
            Offset::from(0_u32),
            Offset::from(3_u32),
        );
    assert_eq!(
        alias, derived,
        "source alias reuses existing derived symbol"
    );
    assert_eq!(
        author_fixture::table().text_of(&symbols, source, prefix),
        SymbolText::Text(NameText::from("prefix")),
        "prefix stays readable"
    );
    assert_eq!(
        author_fixture::table().text_of(&symbols, source, derived),
        SymbolText::Text(NameText::from("x.A")),
        "derived symbol stays readable"
    );
    assert_eq!(
        author_fixture::names().name_count(&symbols),
        Count::from(2_usize),
        "no third symbol is created"
    );
}

#[test]
fn interleaved_names_compose_and_clear_without_changing_storage() {
    let source = ByteSlice::from(b"x.Z".as_slice());
    let mut symbols = Symbols::default();
    let derived =
        author_fixture::table().intern_derived(&mut symbols, source, NameText::from("x.A"));
    let original = super::factory::new(crate::author::types_test::fixture_terms::new(Off), Off)
        .intern_source(
            &mut symbols,
            source,
            Offset::from(0_u32),
            Offset::from(3_u32),
        );
    let start = author_fixture::names().begin_name(&symbols);
    author_fixture::names().push_name(&mut symbols, source, derived);
    author_fixture::names().push_name(&mut symbols, source, original);
    let composed = author_fixture::names().end_name(&mut symbols, source, start);
    assert_eq!(
        author_fixture::table().text_of(&symbols, source, composed),
        SymbolText::Text(NameText::from("x.Ax.Z")),
        "composed text matches"
    );
    assert_eq!(
        author_fixture::table().intern_derived(&mut symbols, source, NameText::from("x.Ax.Z")),
        composed,
        "re-interning finds composed symbol"
    );
    author_fixture::table().clear_symbols(&mut symbols);
    assert_eq!(
        author_fixture::names().name_count(&symbols),
        Count::from(0_usize),
        "clearing empties symbols"
    );
    let fresh = super::factory::new(crate::author::types_test::fixture_terms::new(Off), Off)
        .intern_source(
            &mut symbols,
            source,
            Offset::from(0_u32),
            Offset::from(3_u32),
        );
    assert_eq!(
        author_fixture::table().text_of(&symbols, source, fresh),
        SymbolText::Text(NameText::from("x.Z")),
        "fresh source symbol reads back"
    );
    assert!(
        author_fixture::names()
            .derived_of(&symbols)
            .as_ref()
            .is_empty(),
        "derived bytes stay empty after clear"
    );
}

#[test]
fn cross_file_names_require_derived_storage_and_report_missing_places() {
    let source = ByteSlice::from(b"x.A x.Z".as_slice());
    let mut symbols = Symbols::default();
    let from_source = super::factory::new(crate::author::types_test::fixture_terms::new(Off), Off)
        .intern_source(
            &mut symbols,
            source,
            Offset::from(0_u32),
            Offset::from(3_u32),
        );
    assert_eq!(
        service::name_made_across(&symbols, from_source),
        Err(service::SymbolFailure::NotDerived),
        "source symbol cannot be exported as cross-file derived"
    );
    let forged = Name {
        hash: service::fingerprint(ByteSlice::from(b"x.A".as_slice())),
        place: PlaceNumber::from(u32::from(PlaceNumber::CROSS_PLACE) | u32::from(from_source)),
    };
    assert_eq!(
        author_fixture::table().place_of(forged, &[], &symbols),
        PlaceLookup::NoCrossFilePlace,
        "forged cross-file source symbol is refused"
    );
    let missing_file_name = Name {
        hash: service::fingerprint(ByteSlice::from(b"x.A".as_slice())),
        place: PlaceNumber::from(5_u32),
    };
    assert_eq!(
        author_fixture::table().place_of(missing_file_name, &[], &symbols),
        PlaceLookup::NoFilePlace,
        "out-of-range file place reports NoFilePlace"
    );
    let from_derived =
        author_fixture::table().intern_derived(&mut symbols, source, NameText::from("x.Z"));
    let Ok(retained) = service::name_made_across(&symbols, from_derived) else {
        panic!("derived name exports across files");
    };
    let alias = super::factory::new(crate::author::types_test::fixture_terms::new(Off), Off)
        .intern_source(
            &mut symbols,
            source,
            Offset::from(4_u32),
            Offset::from(7_u32),
        );
    assert_eq!(alias, from_derived, "alias shares derived symbol");
    assert_eq!(
        service::name_made_across(&symbols, alias),
        Ok(retained),
        "alias keeps cross-file export"
    );
    let PlaceLookup::Found(place) = author_fixture::table().place_of(retained, &[], &symbols)
    else {
        panic!("cross-file derived place resolves");
    };
    assert_eq!(
        place.origin,
        Origin::Derived(WorkerNumber::CROSS_FILE),
        "cross-file origin"
    );
    let non_utf8 = ByteSlice::from(&[0xff_u8][..]);
    let bad = super::factory::new(crate::author::types_test::fixture_terms::new(Off), Off)
        .intern_source(
            &mut symbols,
            non_utf8,
            Offset::from(0_u32),
            Offset::from(1_u32),
        );
    assert_eq!(
        author_fixture::table().text_of(&symbols, non_utf8, bad),
        SymbolText::NotUtf8,
        "invalid UTF-8 source slice reports NotUtf8"
    );
    assert_eq!(
        author_fixture::table().text_of(&symbols, source, Symbol::NO_SYMBOL),
        SymbolText::NoBytes,
        "NO_SYMBOL reports NoBytes"
    );
}

#[test]
fn note_word_round_trips_u64_and_cell_word() {
    let from_raw = NoteWord::from(99_u64);
    let from_cell = NoteWord::from(CellWord::from(99_u64));
    assert_eq!(
        from_raw, from_cell,
        "NoteWord matches across u64 and CellWord"
    );
    assert_eq!(
        u64::from(from_raw),
        99_u64,
        "u64::from recovers NoteWord value"
    );
}
