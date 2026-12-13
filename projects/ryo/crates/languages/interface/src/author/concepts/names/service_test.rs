//! Unit tests for `NamesService`, exported places, and local spelling collision detection.

use super::interface::{NameCompletion as _, Names as _};
use super::service::{NamesService, name_of};
use crate::author::concepts::symbol_table::interface::SymbolTable as _;
use crate::author::concepts::symbol_table::service::{SymbolTableService, intern};
use crate::author::concepts::symbol_table::types::{PlaceLookup, SymbolText, Symbols};
use crate::author::types::{ByteSlice, Bytes};
use ryo_relations::{
    CROSS_FILE, CROSS_PLACE, FileId, Name, NamePlace, Origin, PlaceNumber, TextHash, WorkerNumber,
};
use ryo_table::{Count, NameText, Offset};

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
        let PlaceLookup::Found(place) = SymbolTableService.place_of(name, places, across) else {
            return None;
        };
        let start = usize::try_from(u32::from(place.start)).ok()?;
        let end = usize::try_from(u32::from(place.end)).ok()?;
        let bytes = match place.origin {
            Origin::Derived(worker) if worker == CROSS_FILE => {
                <&[u8]>::from(NamesService.derived_of(across).as_slice())
            }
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
    let source = ByteSlice::from(&b"ab.cd"[..]);
    let mut symbols = Symbols::default();
    let first = intern(
        &mut symbols,
        source,
        Offset::from(0_u32),
        Offset::from(2_u32),
    );
    let start = NamesService.begin_name(&symbols);
    NamesService.push_name(&mut symbols, source, first);
    NamesService.push_text(&mut symbols, NameText::from("."));
    NamesService.push_span(
        &mut symbols,
        source,
        Offset::from(3_u32),
        Offset::from(5_u32),
    );
    let kit = crate::author::service_test::completion::fixtures::LeafLog::default();
    let names = super::service::NameCompletionService::new(NamesService, kit.clone());
    let made = names.end_name(&mut symbols, source, start);

    let second_start = NamesService.begin_name(&symbols);
    NamesService.push_text(&mut symbols, NameText::from("ab.cd"));
    let again = names.end_name(&mut symbols, source, second_start);
    assert_eq!(
        <&[u8]>::from(NamesService.derived_of(&symbols).as_slice()),
        b"ab.cd",
        "duplicate name releases only the staged suffix"
    );
    let point = instrumentation::PointName::from(
        "ryo_language::author::concepts::names::service::NameCompletionService.end_name",
    );
    assert_eq!(
        *kit.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
        [point, point],
        "both insert and reuse reach the requesting worker"
    );

    assert_eq!(
        SymbolTableService.text_of(&symbols, source, made),
        SymbolText::Text(NameText::from("ab.cd")),
        "composed pieces form the whole text"
    );
    assert_eq!(made, again, "duplicate composed text reuses its symbol");
    assert_eq!(
        NamesService.name_count(&symbols),
        Count::from(2_usize),
        "only two symbols exist"
    );
}

#[test]
fn a_name_leaves_its_file_as_a_place_or_a_copy() {
    let source = ByteSlice::from(&b"main"[..]);
    let mut symbols = Symbols::default();
    let in_file = intern(
        &mut symbols,
        source,
        Offset::from(0_u32),
        Offset::from(4_u32),
    );
    let made = SymbolTableService.intern_derived(&mut symbols, source, NameText::from("made"));
    let mut arena = Bytes::default();
    let mut places = Vec::new();
    let in_file_name = name_of(
        &symbols,
        source,
        in_file,
        FileId::from(0_u32),
        WorkerNumber::from(0_u32),
        &mut arena,
        &mut places,
    );
    let copied = name_of(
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
        <&[u8]>::from(NamesService.derived_of(&symbols).as_slice()),
        b"made",
        "derived_of exposes the derived buffer"
    );
    assert!(
        NamesService.places_of(&symbols).is_empty(),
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
    let derived_bee = SymbolTableService.intern_derived(
        &mut across,
        ByteSlice::from(&[][..]),
        NameText::from("bee"),
    );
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
        place: PlaceNumber::from(u32::from(CROSS_PLACE) | u32::from(derived_bee)),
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

/// Returns a reserved fixture ID instead of interning the staged spelling.
struct SelectedCompletion;

impl super::interface::NameCompletion for SelectedCompletion {
    fn end_name(
        &self,
        _: &mut Symbols,
        _: ByteSlice<'_>,
        _: super::types::NameStart,
    ) -> ryo_relations::Symbol {
        ryo_relations::Symbol::from(73_u32)
    }
}

#[test]
fn completion_returns_the_selected_policy_symbol() {
    let mut symbols = Symbols::default();
    let start = NamesService.begin_name(&symbols);
    NamesService.push_text(&mut symbols, NameText::from("staged"));
    let names =
        super::service::NameCompletionService::new(SelectedCompletion, instrumentation::Off);
    assert_eq!(
        names.end_name(&mut symbols, ByteSlice::from(&b""[..]), start),
        ryo_relations::Symbol::from(73_u32)
    );
}
