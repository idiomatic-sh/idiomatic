//! Verify projected visit fields independently of traversal.
use super::schema::EdgeVisit;
use crate::operator_catalog::concepts::row_write::schema::InternalRow;
use crate::test_tables::TestTable;
use ryo_table::table::types::CellKind;
use ryo_table::table_columns::interface::TableColumnsServicePort as _;

#[test]
fn visit_width_preserves_root_and_edge_fields_despite_short_or_long_kind_lists() {
    let roots = TestTable::from_rows(&crate::test_dispatch::numeric_shape(2), &[&[7, 9]]);
    let reader = roots.reader();
    let visit = EdgeVisit {
        row: 0.into(),
        roots: &[reader.column(0.into()), reader.column(1.into())],
        source: 9.into(),
        destination: 8.into(),
        edge: 4.into(),
        sequence: 3.into(),
    };
    let short = InternalRow::from((&visit, [CellKind::File, CellKind::Node].as_slice())).0;
    assert_eq!(short.kinds.len(), short.values.len());
    assert_eq!(
        short.kinds.collect::<Vec<_>>(),
        [
            CellKind::File,
            CellKind::Node,
            CellKind::Number,
            CellKind::Number,
            CellKind::Number,
            CellKind::Number
        ]
    );
    assert_eq!(
        short.values.map(u64::from).collect::<Vec<_>>(),
        [7, 9, 9, 8, 4, 3]
    );
    let long = InternalRow::from((&visit, [CellKind::Node; 7].as_slice())).0;
    assert_eq!(long.kinds.len(), long.values.len());
    assert_eq!(long.kinds.collect::<Vec<_>>(), [CellKind::Node; 6]);
    assert_eq!(
        long.values.map(u64::from).collect::<Vec<_>>(),
        [7, 9, 9, 8, 4, 3]
    );
}
