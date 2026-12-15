//! Cells regression cases.
use super::interface::CellsServicePort;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::{SourceDependency, SourceDependencyRow};
use crate::catalog::types::CatalogMembership;
use crate::cells::interface::RelationsItem;
use crate::cells::types::{
    FileId, Flag, Integer, Locatedness, Name, NamePlace, NodeId, Origin, PlaceNumber, Value,
    WorkerNumber,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::types::{ByteSpan, CellKind, CellWord, Position};
use std::hash::{DefaultHasher, Hash as _, Hasher as _};

#[test]
fn values_survive_their_bits() {
    let cells = super::factory::new(Off);
    let cases = [
        (CellKind::Node, Value::Node(7_u64.into())),
        (CellKind::Symbol, Value::Symbol(3_u32.into())),
        (CellKind::File, Value::File(17_u32.into())),
        (
            CellKind::Span,
            Value::Span(ByteSpan {
                start: 4_u32.into(),
                end: 9_u32.into(),
            }),
        ),
        (CellKind::Number, Value::Number((-5_i64).into())),
        (CellKind::Flag, Value::Flag(Flag::Raised)),
    ];
    for (kind, value) in cases {
        assert_eq!(cells.decode(kind, cells.to_bits(value)), value);
    }
}

#[test]
fn a_cross_file_name_is_equal_ordered_and_hashed_by_its_hash() {
    let cells = super::factory::new(Off);
    let name = Name {
        hash: 7_u64.into(),
        place: 17_u32.into(),
    };
    let derived = Name {
        place: PlaceNumber::CROSS_PLACE,
        ..name
    };
    assert_eq!(name, derived);
    assert_eq!(name.cmp(&derived), std::cmp::Ordering::Equal);
    let hash = |value: Name| {
        let mut hash = DefaultHasher::new();
        value.hash(&mut hash);
        hash.finish()
    };
    assert_eq!(hash(name), hash(derived));
    let bits = cells.to_bits(Value::Name(name));
    assert_eq!(bits, cells.to_bits(Value::Name(derived)));
    assert_ne!(
        name,
        Name {
            hash: 8_u64.into(),
            ..name
        }
    );
    for kind in [
        CellKind::Node,
        CellKind::File,
        CellKind::Span,
        CellKind::Symbol,
        CellKind::Number,
    ] {
        assert_eq!(cells.to_bits(cells.decode(kind, bits)), bits);
    }
    assert_eq!(
        cells.decode(CellKind::Flag, bits),
        Value::Flag(Flag::Raised)
    );
}

#[test]
fn node_halves_and_reserved_locations_preserve_their_stored_meaning() {
    let cells = super::factory::new(Off);
    let file = FileId::from(42_u32.to_le_bytes());
    let position = 17_u32.into();
    let node = cells.node_id(file, position);
    assert_eq!(cells.node_file(node), file);
    assert_eq!(cells.node_position(node), position);
    let diagnostic = cells.diagnostic_id(file, 3_u32.into());
    assert_eq!(NodeId::DIAGNOSTIC_BASE, Position::from(0x8000_0000));
    assert_eq!(u32::from(PlaceNumber::CROSS_PLACE), 0x8000_0000);
    assert_eq!(
        u32::from(cells.node_position(diagnostic)),
        u32::from(NodeId::DIAGNOSTIC_BASE) + 3
    );
    assert_eq!(i64::from(Integer::from((-42_i64).to_le_bytes())), -42);
    assert_eq!(u32::from(FileId::NO_FILE), u32::MAX);
    assert_eq!(u32::from(WorkerNumber::CROSS_FILE), u32::MAX);
    let located = NamePlace {
        origin: Origin::Derived(WorkerNumber::CROSS_FILE),
        file,
        start: 2_u32.into(),
        end: 5_u32.into(),
    };
    assert_eq!(located.file, file);
    assert_eq!(located.origin, Origin::Derived(WorkerNumber::CROSS_FILE));
    assert_eq!(
        cells.location(ByteSpan {
            start: located.start,
            end: located.end
        }),
        Locatedness::Located
    );
    assert_eq!(cells.location(ByteSpan::NO_SPAN), Locatedness::Absent);
}

#[test]
fn row_encoding_preserves_both_span_halves_and_the_symbol() {
    let kit = Recorder::default();
    check(&super::factory::new(kit.clone()));
    let snapshot = kit.snapshot().expect("encoding completed");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points.len(), 1);
    assert_eq!(points["relations.cells.encode-row"].calls, 1);
}
fn check(encoder: &impl CellsServicePort) {
    let file = FileId::from(23_u32);
    let position = Position::from(91_u32);
    let node = encoder.node_id(file, position);
    let expected_node = NodeId::from(0x0000_0017_0000_005b_u64);
    assert_eq!(encoder.node_id(file, position), expected_node);
    assert_eq!(
        encoder.diagnostic_id(file, 2_u32.into()),
        NodeId::from(0x0000_0017_8000_0002_u64)
    );
    assert_eq!(
        encoder.to_bits(Value::Node(node)),
        0x0000_0017_0000_005b_u64.into()
    );
    assert_eq!(
        encoder.decode(CellKind::Node, 0x0000_0017_0000_005b_u64.into()),
        Value::Node(expected_node)
    );
    assert_eq!(encoder.node_file(node), file);
    assert_eq!(encoder.node_position(node), position);
    let diagnostic = encoder.diagnostic_id(file, 2_u32.into());
    assert_eq!(u32::from(encoder.node_position(diagnostic)), 0x8000_0002);
    let bits = encoder.to_bits(Value::Node(node));
    assert_eq!(encoder.decode(CellKind::Node, bits), Value::Node(node));
    assert_eq!(encoder.location(ByteSpan::NO_SPAN), Locatedness::Absent);
    let dependency = SourceDependencyRow {
        source: 3_u32.into(),
        target: 7_u32.into(),
        span: ByteSpan {
            start: 2_u32.into(),
            end: 11_u32.into(),
        },
        written: 97_u32.into(),
    };
    let expected = [3_u64, 7, 8_589_934_603, 97].map(CellWord::from);
    assert_eq!(encoder.encode_row::<SourceDependency>(dependency), expected);
    assert_eq!(<[CellWord; 4]>::from(dependency), expected);
}

/// Exercise the production encoder selected for this exact registered declaration.
pub(crate) fn encode<D>(row: <D::Item as RelationsItem>::Row) -> <D::Item as RelationsItem>::Words
where
    D: RelationDeclaration,
    CatalogMembership: From<[D::Item; 0]>,
{
    super::factory::new(Off).encode_row::<D::Item>(row)
}
