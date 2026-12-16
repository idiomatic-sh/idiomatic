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

fn malformed()
-> ProjectedRow<impl ExactSizeIterator<Item = CellKind>, impl ExactSizeIterator<Item = CellWord>> {
    ProjectedRow {
        kinds: std::iter::empty(),
        values: std::iter::once(CellWord::from(7)),
    }
}
fn valid()
-> ProjectedRow<impl ExactSizeIterator<Item = CellKind>, impl ExactSizeIterator<Item = CellWord>> {
    ProjectedRow {
        kinds: std::iter::once(CellKind::Flag),
        values: std::iter::once(CellWord::from(1)),
    }
}

#[test]
#[should_panic(expected = "one kind per prefix field")]
fn a_bad_prefix_cannot_shift_suffix_kinds() {
    let _row = ProjectedRow::from((malformed(), valid()));
}
#[test]
#[should_panic(expected = "one kind per suffix field")]
fn a_bad_suffix_cannot_fabricate_a_kind() {
    let _row = ProjectedRow::from((valid(), malformed()));
}
