//! Joining projected streams preserves empty prefixes, kind order and exact lengths.
use super::schema::ProjectedRow;
use ryo_table::table::types::{CellKind, CellWord};

#[test]
fn concatenation_keeps_the_schema_and_values_aligned() {
    let empty = ProjectedRow {
        kinds: std::iter::empty(),
        values: std::iter::empty(),
    };
    let single = ProjectedRow {
        kinds: std::iter::once(CellKind::Node),
        values: std::iter::once(CellWord::from(7)),
    };
    let prefix = ProjectedRow::from((empty, single));
    let tail = ProjectedRow {
        kinds: [CellKind::Flag, CellKind::Number].into_iter(),
        values: [CellWord::from(1_u64), 11.into()].into_iter(),
    };
    let row = ProjectedRow::from((prefix, tail));
    assert_eq!(row.kinds.len(), 3);
    assert_eq!(row.values.len(), 3);
    assert_eq!(
        row.kinds.collect::<Vec<_>>(),
        [CellKind::Node, CellKind::Flag, CellKind::Number]
    );
    assert_eq!(row.values.map(u64::from).collect::<Vec<_>>(), [7, 1, 11]);
}

#[test]
fn mismatched_field_counts_cannot_shift_the_suffix_or_fabricate_a_cell() {
    let malformed = || ProjectedRow {
        kinds: std::iter::empty::<CellKind>(),
        values: std::iter::once(CellWord::from(7_u64)),
    };
    let valid = || ProjectedRow {
        kinds: std::iter::once(CellKind::Flag),
        values: std::iter::once(CellWord::from(1_u64)),
    };
    assert!(std::panic::catch_unwind(|| ProjectedRow::from((malformed(), valid()))).is_err());
    assert!(std::panic::catch_unwind(|| ProjectedRow::from((valid(), malformed()))).is_err());
}
