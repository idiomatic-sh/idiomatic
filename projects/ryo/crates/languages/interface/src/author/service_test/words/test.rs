//! Unit tests for private `words` value, cell-kind, and name-place codecs.
use super::fixtures;
use super::fixtures::{decode_kind, decode_places};
use ryo_relations::cells::types::{
    FileId, Flag, Integer, Name, NamePlace, NodeId, Origin, PlaceNumber, TextHash, Value as Cell,
    WorkerNumber,
};
use ryo_relations::terms::types::Symbol;
use ryo_table::table::types::{ByteSpan, CellKind, Offset};

#[test]
fn every_kind_of_value_survives_being_words() {
    let values = [
        Cell::Node(NodeId::from(7_u64)),
        Cell::Symbol(Symbol::from(3_u32)),
        Cell::Name(Name {
            hash: TextHash::from(77_u64),
            place: PlaceNumber::from(2_u32),
        }),
        Cell::Name(Name {
            hash: TextHash::from(88_u64),
            place: PlaceNumber::from(0_u32),
        }),
        Cell::File(FileId::from(4_u32)),
        Cell::Span(ByteSpan {
            start: Offset::from(4_u32),
            end: Offset::from(9_u32),
        }),
        Cell::Number(Integer::from(-5_i64)),
        Cell::Flag(Flag::Raised),
    ];
    let mut encoded = Vec::new();
    for value in values {
        fixtures::encode_value(value, &mut encoded);
    }
    let mut read = encoded.iter().copied();
    for expected in values {
        assert_eq!(
            fixtures::decode_value(&mut read),
            Some(expected),
            "value round-trips"
        );
    }

    let kinds = [
        CellKind::Node,
        CellKind::Symbol,
        CellKind::File,
        CellKind::Span,
        CellKind::Number,
        CellKind::Flag,
    ];
    let mut encoded_kinds = Vec::new();
    for kind in kinds {
        fixtures::encode_kind(kind, &mut encoded_kinds);
    }
    let mut read_kinds = encoded_kinds.iter().copied();
    for expected in kinds {
        assert_eq!(
            decode_kind(&mut read_kinds),
            Some(expected),
            "cell kind round-trips"
        );
    }
}

#[test]
fn places_survive_being_words() {
    let places = [
        NamePlace {
            origin: Origin::Derived(WorkerNumber::from(3_u32)),
            file: FileId::from(1_u32),
            start: Offset::from(0_u32),
            end: Offset::from(4_u32),
        },
        NamePlace {
            origin: Origin::Source,
            file: FileId::from(2_u32),
            start: Offset::from(5_u32),
            end: Offset::from(9_u32),
        },
    ];
    let mut encoded = Vec::new();
    fixtures::encode_places(&places, &mut encoded);
    let mut decoded = Vec::new();
    assert!(
        decode_places(&mut encoded.iter().copied(), &mut decoded).is_some(),
        "encoded places decode cleanly"
    );
    assert_eq!(decoded, places, "decoded places match original slice");
}

#[test]
fn a_name_survives_being_words_with_its_place() {
    let expected = Name {
        hash: TextHash::from(5_u64),
        place: PlaceNumber::from(9_u32),
    };
    let mut encoded = Vec::new();
    fixtures::encode_value(Cell::Name(expected), &mut encoded);
    let mut read = encoded.iter().copied();
    let Some(Cell::Name(actual)) = fixtures::decode_value(&mut read) else {
        panic!("encoded Name should decode as Cell::Name");
    };
    let actual_hash = actual.hash;
    let actual_place = actual.place;
    let expected_hash = expected.hash;
    let expected_place = expected.place;
    assert_eq!(actual_hash, expected_hash, "name hash round-trips");
    assert_eq!(actual_place, expected_place, "name place round-trips");
}
