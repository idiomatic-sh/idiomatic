//! Unit tests for partition column lookup and shape matching helpers.

use crate::partition::concepts::columns::service::{
    find_column_index, find_column_kind, same_column_names, shape_column,
};
use crate::partition::concepts::columns::types::ShapeMatch;
use ryo_table::{CellKind, ColumnName, ColumnNumber, NameText, Shape, ShapeColumn};

#[test]
fn column_lookup_and_shape_matching_resolve_by_name() {
    let shape = Shape::from(vec![
        ShapeColumn {
            name: ColumnName::from(String::from("id")),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: ColumnName::from(String::from("file")),
            kind: CellKind::File,
        },
    ]);
    assert_eq!(
        find_column_index(&shape, NameText::from("file")),
        Some(ColumnNumber::from(1_u32))
    );
    assert_eq!(
        find_column_kind(&shape, NameText::from("id")),
        Some(CellKind::Node)
    );
    assert_eq!(
        shape_column(&shape, ColumnNumber::from(0_u32)).map(|col| col.kind),
        Some(CellKind::Node)
    );
    assert_eq!(same_column_names(&shape, &shape), ShapeMatch::Same);
}
