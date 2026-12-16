//! Verify the complete projection before a destination can truncate its iterators.
use super::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::whole_row::interface::WholeRowServicePort as _;
use crate::test_tables::TestTable;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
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
        let row = columns.selected(0.into());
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
