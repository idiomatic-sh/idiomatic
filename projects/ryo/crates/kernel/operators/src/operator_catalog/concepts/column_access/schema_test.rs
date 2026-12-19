//! Verify the complete projection before a destination can truncate its iterators.
use super::interface::ColumnAccessServicePort as _;
use super::schema::WholeColumns;
use crate::operator_catalog::concepts::row_write::schema::InternalRow;
use crate::test_tables::TestTable;
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};

#[test]
fn projection_preserves_each_field_kind_and_exact_width() {
    let shape = Shape::from(vec![
        ShapeColumn {
            name: "owner".to_owned().into(),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: "size".to_owned().into(),
            kind: CellKind::Number,
        },
    ]);
    let table = TestTable::from_rows(&shape, &[&[7, 12]]);
    let reader = table.reader();
    let columns = reader.all_columns().unwrap();
    let original = columns.as_ref().as_ptr();
    {
        let row = InternalRow::from((&columns, 0.into())).0;
        assert_eq!(columns.as_ref().len(), 2);
        assert_eq!(
            row.kinds.collect::<Vec<_>>(),
            [CellKind::Node, CellKind::Number]
        );
        assert_eq!(row.values.map(u64::from).collect::<Vec<_>>(), [7, 12]);
    }
    let stored = Vec::from(columns);
    assert_eq!(stored.as_ptr(), original);
    assert_eq!(stored[1].at(0.into()), 12.into());
}

#[test]
fn distinct_readers_keep_their_own_schema_and_values() {
    let shape = Shape::from(vec![ShapeColumn {
        name: "node".to_owned().into(),
        kind: CellKind::Node,
    }]);
    let nodes = TestTable::from_rows(&shape, &[&[7]]);
    let numbers = TestTable::from_rows(&crate::test_dispatch::numeric_shape(1), &[&[11]]);
    let first = nodes.reader();
    let second = numbers.reader();
    let node_columns = first.all_columns().unwrap();
    let numeric_columns = second.all_columns().unwrap();
    check(&numeric_columns, CellKind::Number, 11);
    check(&node_columns, CellKind::Node, 7);
}
fn check(
    columns: &WholeColumns<
        impl ExactSizeIterator<Item = CellKind> + Clone,
        impl ColumnReadServicePort,
    >,
    kind: CellKind,
    expected: u64,
) {
    let row = InternalRow::from((columns, 0.into())).0;
    assert_eq!(row.kinds.collect::<Vec<_>>(), [kind]);
    assert_eq!(row.values.map(u64::from).collect::<Vec<_>>(), [expected]);
    let extended = InternalRow::from((columns, 0.into(), CellKind::Flag, 1.into())).0;
    assert_eq!(extended.kinds.collect::<Vec<_>>(), [kind, CellKind::Flag]);
    assert_eq!(
        extended.values.map(u64::from).collect::<Vec<_>>(),
        [expected, 1]
    );
}
