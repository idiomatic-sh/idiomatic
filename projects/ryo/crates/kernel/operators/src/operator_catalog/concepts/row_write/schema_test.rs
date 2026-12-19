//! Joining projected streams preserves empty prefixes, kind order and exact lengths.
use super::interface::RowWriteServicePort as _;
use super::schema::ProjectedRow;
use crate::operator_catalog::concepts::row_write::schema::InternalRow;
use crate::test_tables::TestWriter;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::ShapeColumn;
use ryo_table::table::types::{CellKind, CellWord};
use ryo_table::table_write::interface::TableWriteServicePort as _;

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
    let prefix = InternalRow::from((empty, single)).0;
    let tail = ProjectedRow {
        kinds: [CellKind::Flag, CellKind::Number].into_iter(),
        values: [CellWord::from(1_u64), 11.into()].into_iter(),
    };
    let row = InternalRow::from((prefix, tail)).0;
    assert_eq!(row.kinds.len(), 3);
    assert_eq!(row.values.len(), 3);
    assert_eq!(
        row.kinds.collect::<Vec<_>>(),
        [CellKind::Node, CellKind::Flag, CellKind::Number]
    );
    assert_eq!(row.values.map(u64::from).collect::<Vec<_>>(), [7, 1, 11]);
}

#[test]
fn consuming_a_partial_projection_resumes_at_the_first_unread_field() {
    let left = ProjectedRow {
        kinds: [CellKind::Node, CellKind::Number].into_iter(),
        values: [CellWord::from(9), 2.into()].into_iter(),
    };
    let right = ProjectedRow {
        kinds: [CellKind::Number, CellKind::Flag].into_iter(),
        values: [CellWord::from(3), 1.into()].into_iter(),
    };
    let mut joined = InternalRow::from((left, right)).0;
    assert_eq!(joined.values.next(), Some(9.into()));
    assert_eq!(joined.values.len(), 3);
    let digits = joined
        .values
        .fold(0_u64, |acc, word| acc * 10 + u64::from(word));
    assert_eq!(digits, 231);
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
    let _row = InternalRow::from((malformed(), valid())).0;
}
#[test]
#[should_panic(expected = "one kind per suffix field")]
fn a_bad_suffix_cannot_fabricate_a_kind() {
    let _row = InternalRow::from((valid(), malformed())).0;
}

#[test]
fn projects_kinds_and_cells_into_a_single_stored_row() {
    let row = ProjectedRow {
        kinds: [CellKind::Node, CellKind::Number].into_iter(),
        values: [CellWord::from(10), CellWord::from(11)].into_iter(),
    };
    let shape = Shape::from(vec![
        ShapeColumn {
            name: "id".to_owned().into(),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: "ordinal".to_owned().into(),
            kind: CellKind::Number,
        },
    ]);
    assert_eq!(
        row.kinds.clone().collect::<Vec<_>>(),
        [CellKind::Node, CellKind::Number]
    );
    let mut writer = TestWriter::new(&shape);
    writer.project_row(row);
    let result = writer.finish();
    assert_eq!(result.rows_as_words(), [[10, 11]]);
}
