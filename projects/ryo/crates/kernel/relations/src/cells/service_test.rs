//! Cells regression cases.
use crate::{
    CellsService,
    cells::{
        interface::Cells as _,
        types::{Flag, Name, PlaceNumber, Value},
    },
};
use ryo_table::table::types::{ByteSpan, CellKind};

#[test]
fn values_survive_their_bits() {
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
        assert_eq!(
            CellsService.decode(kind, CellsService.to_bits(value)),
            value
        );
    }
}

#[test]
fn a_cross_file_name_is_equal_ordered_and_hashed_by_its_hash() {
    use std::hash::{DefaultHasher, Hash as _, Hasher as _};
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
    let bits = CellsService.to_bits(Value::Name(name));
    assert_eq!(bits, CellsService.to_bits(Value::Name(derived)));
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
        assert_eq!(CellsService.to_bits(CellsService.decode(kind, bits)), bits);
    }
    assert_eq!(
        CellsService.decode(CellKind::Flag, bits),
        Value::Flag(Flag::Raised)
    );
}

#[test]
fn node_halves_and_reserved_locations_preserve_their_stored_meaning() {
    use super::service::{file_id_from_le_bytes, integer_from_le_bytes};
    use crate::cells::types::{FileId, Locatedness, NamePlace, NodeId, Origin, WorkerNumber};
    let file = file_id_from_le_bytes(42_u32.to_le_bytes());
    let position = 17_u32.into();
    let node = CellsService.node_id(file, position);
    assert_eq!(CellsService.node_file(node), file);
    assert_eq!(CellsService.node_position(node), position);
    let diagnostic = CellsService.diagnostic_id(file, 3_u32.into());
    assert_eq!(
        NodeId::DIAGNOSTIC_BASE,
        ryo_table::table::types::Position::from(0x8000_0000)
    );
    assert_eq!(u32::from(PlaceNumber::CROSS_PLACE), 0x8000_0000);
    assert_eq!(
        u32::from(CellsService.node_position(diagnostic)),
        u32::from(NodeId::DIAGNOSTIC_BASE) + 3
    );
    assert_eq!(
        i64::from(integer_from_le_bytes((-42_i64).to_le_bytes())),
        -42
    );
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
        CellsService.location(ByteSpan {
            start: located.start,
            end: located.end
        }),
        Locatedness::Located
    );
    assert_eq!(
        CellsService.location(ByteSpan::NO_SPAN),
        Locatedness::Absent
    );
}

#[test]
fn row_encoding_preserves_both_span_halves_and_the_symbol() {
    use super::interface::EncodeRow as _;
    use super::service::RowEncoder;
    use crate::catalog::types::{SourceDependency, SourceDependencyRow};
    let kit = instrumentation::recording::Recorder::default();
    let encoder = RowEncoder::new(kit.clone());
    let dependency = SourceDependencyRow {
        source: 3_u32.into(),
        target: 7_u32.into(),
        span: ByteSpan {
            start: 2_u32.into(),
            end: 11_u32.into(),
        },
        written: 97_u32.into(),
    };
    for words in [
        CellsService.encode_row::<SourceDependency>(dependency),
        encoder.encode_row::<SourceDependency>(dependency),
    ] {
        assert_eq!(words.map(u64::from), [3, 7, 8_589_934_603, 97]);
    }
    let snapshot = kit.snapshot().expect("encoding completed");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points.len(), 1);
    assert_eq!(points["relations.cells.encode-row"].calls, 1);
}
