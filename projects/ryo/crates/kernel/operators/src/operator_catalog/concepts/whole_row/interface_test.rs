//! Verify a borrowed row keeps its schema when other readers are open.
use super::interface::WholeRowServicePort;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::test_tables::TestTable;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};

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
fn check(columns: &impl WholeRowServicePort, kind: CellKind, expected: u64) {
    let row = columns.selected(0.into());
    assert_eq!(row.kinds.collect::<Vec<_>>(), [kind]);
    assert_eq!(row.values.map(u64::from).collect::<Vec<_>>(), [expected]);
    let extended = columns.with_field(0.into(), CellKind::Flag, 1.into());
    assert_eq!(extended.kinds.collect::<Vec<_>>(), [kind, CellKind::Flag]);
    assert_eq!(
        extended.values.map(u64::from).collect::<Vec<_>>(),
        [expected, 1]
    );
}
