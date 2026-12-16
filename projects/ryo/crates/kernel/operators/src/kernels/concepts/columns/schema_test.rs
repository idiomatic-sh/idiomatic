//! Verify deduplicated column opening, span validation, and row projection helpers.
use crate::kernels::concepts::columns::schema::OpenedColumns;
use crate::operator_catalog::concepts::column_access::factory as column_access;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::columns::schema::DeclaredFieldIndex;
use crate::operator_catalog::concepts::columns::schema::RowNumbers;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::test_tables::{Store, TestTable, TestWriter};
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;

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
        ColumnNumber::try_from(DeclaredFieldIndex(&shape, &String::from("b").into()))
            .expect("b ordinal"),
        1.into()
    );
    assert_eq!(
        RowNumbers::try_from(reader.rows()).expect("rows").count(),
        2
    );

    let mut opened = OpenedColumns::default();
    let first = column_access::new(&reader).open_column(&mut opened, 1.into());
    let second = column_access::new(&reader).open_column(&mut opened, 1.into());
    assert_eq!(first.at(0.into()), second.at(0.into()));
    let bound = column_access::new(&reader).bind_columns(&mut opened, &[1.into(), 0.into()]);
    assert_eq!(bound.as_ref().len(), 2);

    let mut store = Store::<false>::default();
    let out_shape = Shape::from(vec![ShapeColumn {
        name: String::from("b").into(),
        kind: CellKind::Number,
    }]);
    let prepared = store.prepare(&out_shape);
    let mut writer = store.write(&prepared, 1.into());
    RowWriteServicePort::project_row(
        &mut writer,
        column_access::new(&reader).selected(&[first], 1.into()),
    );
    assert_eq!(
        ryo_table::table_write::interface::TableWriteServicePort::finish(writer).rows_as_words(),
        vec![vec![12]]
    );
}

#[test]
fn projected_empty_prefix_preserves_each_row_and_appends_only_requested_fields() {
    let empty = Shape::from(Vec::new());
    let source = TestTable::from_rows(&empty, &[&[], &[]]);
    let reader = source.reader();
    let access = column_access::new(&reader);
    let columns = access.all_columns().unwrap();
    let mut sink = TestWriter::new(&empty);
    for row in [0, 1] {
        RowWriteServicePort::project_row(&mut sink, access.selected(&columns, row.into()));
    }
    assert_eq!(usize::from(sink.finish().rows()), 2);
    let expanded = access.with_field(&columns, 1.into(), CellKind::Number, 41_u64.into());
    assert_eq!(expanded.values.len(), 1);
    assert_eq!(expanded.kinds.collect::<Vec<_>>(), [CellKind::Number]);
    assert_eq!(expanded.values.map(u64::from).collect::<Vec<_>>(), [41]);
}

#[test]
fn checked_span_operands_reject_bad_addresses_before_rejecting_incompatible_kinds() {
    let shape = Shape::from(vec![
        ShapeColumn {
            name: "path".to_owned().into(),
            kind: CellKind::Symbol,
        },
        ShapeColumn {
            name: "range".to_owned().into(),
            kind: CellKind::Span,
        },
    ]);
    let source = TestTable::from_rows(&shape, &[&[77, 88]]);
    let reader = source.reader();
    assert_eq!(
        column_access::new(&reader).require_spans([1.into()]),
        Ok(())
    );
    assert_eq!(
        column_access::new(&reader).require_spans([0.into()]),
        Err(OperatorFault::ShapeMismatch)
    );
    assert_eq!(
        column_access::new(&reader).require_spans([0.into(), 3.into(), 2.into()]),
        Err(OperatorFault::NoSuchColumn { index: 3.into() })
    );
}

#[test]
fn repeated_wide_bindings_preserve_declared_order_beyond_the_inline_capacity() {
    let shape = crate::test_dispatch::numeric_shape(10);
    let source = TestTable::from_rows(&shape, &[&[10, 11, 12, 13, 14, 15, 16, 17, 18, 19]]);
    let reader = source.reader();
    let mut opened = OpenedColumns::default();
    let columns = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 8, 1].map(Into::into);
    for _ in 0_usize..2 {
        let bound = column_access::new(&reader).bind_columns(&mut opened, &columns);
        assert_eq!(
            bound
                .as_ref()
                .iter()
                .map(|column| u64::from(column.at(0.into())))
                .collect::<Vec<_>>(),
            [10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 18, 11]
        );
        assert_eq!(usize::from(opened.len) + opened.overflow.len(), 10);
    }
}
