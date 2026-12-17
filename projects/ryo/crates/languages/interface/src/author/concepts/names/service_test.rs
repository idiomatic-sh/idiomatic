//! Unit tests for `NamesService`, exported places, and local spelling collision detection.
use super::interface::NamesServicePort;
use instrumentation::Off;

use crate::author::concepts::symbol_table::interface::SymbolTableServicePort as _;
use crate::author::concepts::symbol_table::service_test as symbol_table;
use crate::author::concepts::symbol_table::types::{PlaceLookup, SymbolText, Symbols};
use crate::author::service_test::completion::fixtures::LeafLog;
use crate::author::types::{ByteSlice, Bytes};
use instrumentation::PointName;
use ryo_relations::cells::types::{
    FileId, Name, NamePlace, Origin, PlaceNumber, TextHash, WorkerNumber,
};
use ryo_table::table::types::{Count, NameText, Offset};

/// Outcome of comparing two logged spellings sharing one hash inside one arena.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SpellingCheck {
    /// Both places resolved to identical byte spellings.
    SameSpelling,
    /// Two places with the same hash resolved to different spellings.
    EntityInTwoSources,
}

/// Resolves both places inside `arena` (or `across` when `CROSS_PLACE` is set) and checks equality.
fn check_local_pair(
    first: Name,
    second: Name,
    places: &[NamePlace],
    arena: &Bytes,
    across: &Symbols,
) -> SpellingCheck {
    let read_place = |name: Name| -> Option<&[u8]> {
        let PlaceLookup::Found(place) = crate::author::concepts::symbol_table::factory::new(
            crate::author::service_test::terms::new(Off),
            Off,
        )
        .place_of(name, places, across) else {
            return None;
        };
        let start = usize::try_from(u32::from(place.start)).ok()?;
        let end = usize::try_from(u32::from(place.end)).ok()?;
        let bytes = match place.origin {
            Origin::Derived(worker) if worker == WorkerNumber::CROSS_FILE => <&[u8]>::from(
                crate::author::concepts::names::factory::new(
                    crate::author::concepts::symbol_table::factory::new(
                        crate::author::service_test::terms::new(Off),
                        Off,
                    ),
                    Off,
                )
                .derived_of(across)
                .as_slice(),
            ),
            Origin::Derived(_) | Origin::Source => <&[u8]>::from(arena.as_slice()),
        };
        bytes.get(start..end)
    };
    if read_place(first) == read_place(second) {
        SpellingCheck::SameSpelling
    } else {
        SpellingCheck::EntityInTwoSources
    }
}

#[test]
fn a_name_of_pieces_is_the_symbol_of_its_whole_text() {
    let kit = LeafLog::default();
    check(
        &super::factory::new(
            crate::author::concepts::symbol_table::factory::new(
                crate::author::service_test::terms::new(Off),
                Off,
            ),
            kit.clone(),
        ),
        &kit,
    );
}
fn check(names: &impl NamesServicePort, kit: &LeafLog) {
    let source = ByteSlice::from(&b"ab.cd"[..]);
    let mut symbols = Symbols::default();
    let first = crate::author::concepts::symbol_table::factory::new(
        crate::author::service_test::terms::new(Off),
        Off,
    )
    .intern_source(
        &mut symbols,
        source,
        Offset::from(0_u32),
        Offset::from(2_u32),
    );
    let start = names.begin_name(&symbols);
    names.push_name(&mut symbols, source, first);
    names.push_text(&mut symbols, NameText::from("."));
    names.push_span(
        &mut symbols,
        source,
        Offset::from(3_u32),
        Offset::from(5_u32),
    );

    let made = names.end_name(&mut symbols, source, start);

    let second_start = names.begin_name(&symbols);
    names.push_text(&mut symbols, NameText::from("ab.cd"));
    let again = names.end_name(&mut symbols, source, second_start);
    assert_eq!(
        <&[u8]>::from(names.derived_of(&symbols).as_slice()),
        b"ab.cd",
        "duplicate name releases only the staged suffix"
    );
    let point =
        PointName::from("ryo_language::author::concepts::names::service::NamesService.end_name");
    assert_eq!(
        *kit.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
        [point, point],
        "both insert and reuse reach the requesting worker"
    );

    assert_eq!(
        crate::author::concepts::symbol_table::factory::new(
            crate::author::service_test::terms::new(Off),
            Off
        )
        .text_of(&symbols, source, made),
        SymbolText::Text(NameText::from("ab.cd")),
        "composed pieces form the whole text"
    );
    assert_eq!(made, again, "duplicate composed text reuses its symbol");
    assert_eq!(
        names.name_count(&symbols),
        Count::from(2_usize),
        "only two symbols exist"
    );
}

#[test]
fn a_name_leaves_its_file_as_a_place_or_a_copy() {
    let source = ByteSlice::from(&b"main"[..]);
    let mut symbols = Symbols::default();
    let in_file = crate::author::concepts::symbol_table::factory::new(
        crate::author::service_test::terms::new(Off),
        Off,
    )
    .intern_source(
        &mut symbols,
        source,
        Offset::from(0_u32),
        Offset::from(4_u32),
    );
    let made = crate::author::concepts::symbol_table::factory::new(
        crate::author::service_test::terms::new(Off),
        Off,
    )
    .intern_derived(&mut symbols, source, NameText::from("made"));
    let mut arena = Bytes::default();
    let mut places = Vec::new();
    let in_file_name = symbol_table::name_of(
        &symbols,
        source,
        in_file,
        FileId::from(0_u32),
        WorkerNumber::from(0_u32),
        &mut arena,
        &mut places,
    );
    let copied = symbol_table::name_of(
        &symbols,
        source,
        made,
        FileId::from(0_u32),
        WorkerNumber::from(0_u32),
        &mut arena,
        &mut places,
    );
    assert!(in_file_name.is_some(), "source symbol leaves as a place");
    assert!(copied.is_some(), "derived symbol leaves as a copy");
    assert_eq!(places.len(), 2_usize, "two places were logged");
    assert_eq!(
        <&[u8]>::from(arena.as_slice()),
        b"made",
        "arena copies only derived bytes"
    );
    assert_eq!(
        <&[u8]>::from(
            crate::author::concepts::names::factory::new(
                crate::author::concepts::symbol_table::factory::new(
                    crate::author::service_test::terms::new(Off),
                    Off
                ),
                Off
            )
            .derived_of(&symbols)
            .as_slice()
        ),
        b"made",
        "derived_of exposes the derived buffer"
    );
    assert!(
        crate::author::concepts::names::factory::new(
            crate::author::concepts::symbol_table::factory::new(
                crate::author::service_test::terms::new(Off),
                Off
            ),
            Off
        )
        .places_of(&symbols)
        .is_empty(),
        "unused internal places log starts empty"
    );
}

#[test]
fn local_spelling_collision_cases_and_cross_place_resolution() {
    let arena = Bytes::from(b"beebeebat".to_vec());
    let places = vec![
        NamePlace {
            origin: Origin::Derived(WorkerNumber::from(0_u32)),
            file: FileId::from(0_u32),
            start: Offset::from(0_u32),
            end: Offset::from(3_u32),
        },
        NamePlace {
            origin: Origin::Derived(WorkerNumber::from(0_u32)),
            file: FileId::from(1_u32),
            start: Offset::from(3_u32),
            end: Offset::from(6_u32),
        },
        NamePlace {
            origin: Origin::Derived(WorkerNumber::from(0_u32)),
            file: FileId::from(2_u32),
            start: Offset::from(6_u32),
            end: Offset::from(9_u32),
        },
    ];
    let mut across = Symbols::default();
    let derived_bee = crate::author::concepts::symbol_table::factory::new(
        crate::author::service_test::terms::new(Off),
        Off,
    )
    .intern_derived(&mut across, ByteSlice::from(&[][..]), NameText::from("bee"));
    let hash = TextHash::from(7_u64);
    let bee_one = Name {
        hash,
        place: PlaceNumber::from(0_u32),
    };
    let bee_two = Name {
        hash,
        place: PlaceNumber::from(1_u32),
    };
    let bat = Name {
        hash,
        place: PlaceNumber::from(2_u32),
    };
    let cross_bee = Name {
        hash,
        place: PlaceNumber::from(u32::from(PlaceNumber::CROSS_PLACE) | u32::from(derived_bee)),
    };

    assert_eq!(
        check_local_pair(bee_one, bee_two, &places, &arena, &across),
        SpellingCheck::SameSpelling,
        "hash 7 with bee/bee succeeds"
    );
    assert_eq!(
        check_local_pair(bee_one, bat, &places, &arena, &across),
        SpellingCheck::EntityInTwoSources,
        "hash 7 with bee/bat detects collision"
    );
    assert_eq!(
        check_local_pair(bee_one, cross_bee, &places, &arena, &across),
        SpellingCheck::SameSpelling,
        "set CROSS_PLACE resolves derived symbol in across pool"
    );
}
