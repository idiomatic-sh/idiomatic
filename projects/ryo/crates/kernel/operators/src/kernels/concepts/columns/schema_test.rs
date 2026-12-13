//! Verify deduplicated column opening, span validation, and row projection helpers.
use crate::operator_catalog::concepts::column_cache::interface::ColumnCache as _;
use crate::operator_catalog::concepts::read_columns::interface::ReadColumns as _;
use crate::operator_catalog::concepts::row_numbers::interface::RowNumbers as _;
use crate::operator_catalog::concepts::shape_columns::interface::ShapeColumns as _;
use crate::operator_catalog::concepts::write_projection::interface::WriteProjection as _;
use crate::test_tables::{Store, TestTable};
use ryo_table::{CellKind, ColumnRead as _, Shape, ShapeColumn, StoredRead as _, Tables as _};

#[test]
fn opens_columns_once_and_projects_selected_row() {
    let shape = Shape::from(vec![
        ShapeColumn {
            name: String::from("a").into(),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: String::from("b").into(),
            kind: CellKind::Number,
        },
    ]);
    let table = TestTable::from_rows(&shape, &[&[4, 9], &[7, 12]]);
    let reader = table.reader();
    assert_eq!(
        shape.ordinal(&String::from("b").into()).expect("b ordinal"),
        1.into()
    );
    assert_eq!(reader.rows().row_numbers().expect("rows").count(), 2);

    let mut opened = reader.opened_columns();
    let first = opened.open_column(1.into());
    let second = opened.open_column(1.into());
    assert_eq!(first.at(0.into()), second.at(0.into()));
    let bound = opened.bind_columns(&[1.into(), 0.into()]);
    assert_eq!(bound.as_ref().len(), 2);

    let mut store = Store::<false>::default();
    let out_shape = Shape::from(vec![ShapeColumn {
        name: String::from("b").into(),
        kind: CellKind::Number,
    }]);
    let prepared = store.prepare(&out_shape);
    let mut writer = store.write(&prepared, 1.into());
    writer.selected(&reader, &[first], 1.into());
    assert_eq!(
        ryo_table::TableWrite::finish(writer).rows_as_words(),
        vec![vec![12]]
    );
}

#[test]
fn wide_bindings_open_each_ordinal_once_per_reader() {
    use super::schema::INLINE_OPEN;
    use crate::test_tables::{PORTS, PortCall};
    use std::sync::Arc;
    let width = INLINE_OPEN + 2;
    let shape = Shape::from(
        (0..width)
            .map(|ordinal| ShapeColumn {
                name: format!("value{ordinal}").into(),
                kind: CellKind::Number,
            })
            .collect::<Vec<_>>(),
    );
    let left = TestTable::from_rows(&shape, &[&vec![21; width]]);
    let right = TestTable::from_rows(&shape, &[&vec![34; width]]);
    let store = Store::<true>::default();
    let first = store.read(&left);
    let second = store.read(&right);
    let _prior = PORTS.replace(Some(Vec::new()));
    let mut one = first.opened_columns();
    let mut two = second.opened_columns();
    let ids = (0..u32::try_from(width).unwrap())
        .map(ryo_table::ColumnNumber::from)
        .collect::<Vec<_>>();
    for ordinal in &ids {
        assert_eq!(u64::from(one.open_column(*ordinal).at(0.into())), 21);
        assert_eq!(u64::from(two.open_column(*ordinal).at(0.into())), 34);
    }
    for (bound, expected) in [(one.bind_columns(&ids), 21), (two.bind_columns(&ids), 34)] {
        assert_eq!(bound.as_ref().len(), width);
        assert!(
            bound
                .as_ref()
                .iter()
                .all(|cursor| u64::from(cursor.at(0.into())) == expected)
        );
    }
    let calls = PORTS.take().expect("cursor trace");
    assert_eq!(calls.len(), 2 * width);
    for table in [&left, &right] {
        for id in &ids {
            assert!(calls.contains(&PortCall::Column(Arc::as_ptr(table.as_ref()).addr(), *id)));
        }
    }
}
