//! Verify deduplicated column opening, span validation, and row projection helpers.
use crate::operator_catalog::concepts::columns::service::{
    bind_columns, open_column, opened_columns, ordinal, row_numbers, selected,
};
use crate::test_tables::{Store, TestTable};
use ryo_table::{
    column_read::interface::ColumnReadServicePort as _,
    stored_read::interface::StoredReadServicePort as _,
    table::{
        schema::Shape,
        types::{CellKind, ShapeColumn},
    },
    worker_tables::interface::WorkerTablesServicePort as _,
};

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
        ordinal(&shape, &String::from("b").into()).expect("b ordinal"),
        1.into()
    );
    assert_eq!(row_numbers(reader.rows()).expect("rows").count(), 2);

    let mut opened = opened_columns();
    let first = open_column(&mut opened, &reader, 1.into());
    let second = open_column(&mut opened, &reader, 1.into());
    assert_eq!(first.at(0.into()), second.at(0.into()));
    let bound = bind_columns(&mut opened, &reader, &[1.into(), 0.into()]);
    assert_eq!(bound.as_ref().len(), 2);

    let mut store = Store::<false>::default();
    let out_shape = Shape::from(vec![ShapeColumn {
        name: String::from("b").into(),
        kind: CellKind::Number,
    }]);
    let prepared = store.prepare(&out_shape);
    let mut writer = store.write(&prepared, 1.into());
    selected(&mut writer, &reader, &[first], 1.into());
    assert_eq!(
        ryo_table::table_write::interface::TableWriteServicePort::finish(writer).rows_as_words(),
        vec![vec![12]]
    );
}
