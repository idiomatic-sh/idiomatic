//! Verify cursor reuse, column order and projection on the supplied reader.
use crate::kernels::concepts::graph_read_binding::types::GraphKeys;

use super::interface::ColumnAccessServicePort;
use crate::kernels::concepts::columns::schema::OpenedColumns;
use crate::kernels::concepts::graph_output::interface::GraphOutputServicePort as _;
use crate::kernels::concepts::partitions::schema::{
    GraphColumns, PartitionProbe, PartitionRow, Partitions,
};
use crate::operator_catalog::concepts::row_write::{
    interface::RowWriteServicePort, schema::ProjectedRow,
};
use crate::operator_catalog::errors::OperatorFault;
use crate::test_tables::{TestTable, TestWriter};
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, CellWord, Count, RowCount, RowNumber};
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use std::cell::Cell;

#[test]
fn opens_and_projects_the_selected_reader() {
    let shape = crate::test_dispatch::numeric_shape(2);
    let table = TestTable::from_rows(&shape, &[&[13, 5], &[7, 11]]);
    let mut output = TestWriter::new(&crate::test_dispatch::numeric_shape(3));
    check(&table.reader(), &mut output);
    assert_eq!(output.finish().rows_as_words(), [[1, 2, 3], [11, 42, 47]]);
}
fn check(reader: &impl ColumnAccessServicePort, output: &mut impl RowWriteServicePort) {
    assert_eq!(
        reader
            .batches()
            .map(|column| column.map(u64::from).collect::<Vec<_>>())
            .collect::<Vec<_>>(),
        [[13, 7], [5, 11]]
    );
    assert_eq!(
        reader
            .gathered(&[1.into(), 0.into()], &[1.into(), 0.into(), 1.into()])
            .map(|column| column.map(u64::from).collect::<Vec<_>>())
            .collect::<Vec<_>>(),
        [[11, 5], [7, 13], [11, 5]]
    );
    let mut opened = OpenedColumns::default();
    let value = reader.open_column(&mut opened, 1.into());
    assert_eq!(value.at(0.into()), 5.into());
    let keys = reader.bind_columns(&mut opened, &[1.into()]);
    assert_eq!(keys.as_ref()[0].at(1.into()), 11.into());
    check_partitions(keys.as_ref());
    assert_eq!(usize::from(opened.len), 1);
    assert_eq!(
        reader.require_spans([0.into()]),
        Err(OperatorFault::ShapeMismatch)
    );
    assert_eq!(
        reader.require_spans([0.into(), 2.into()]),
        Err(OperatorFault::NoSuchColumn { index: 2.into() })
    );
    let ordinals = [ColumnNumber::from(1)];
    let single = reader.cursors(&ordinals);
    assert_eq!(single[0].at(1.into()), 11.into());
    let counted = reader.with_count(0.into(), &ordinals, &single, Some(31.into()), 2.into());
    check_words(counted, &[5, 31, 2]);
    let all = reader.all_columns().unwrap();
    assert_eq!(all.as_ref().len(), 2);
    check_words(ProjectedRow::from((&all, 1.into())), &[7, 11]);
    check_words(
        ProjectedRow::from((&all, 0.into(), CellKind::Number, 17.into())),
        &[13, 5, 17],
    );
    check_words(
        ProjectedRow::from((
            &all,
            1.into(),
            ProjectedRow {
                kinds: [CellKind::Number; 2].into_iter(),
                values: [19.into(), 23.into()].into_iter(),
            },
        )),
        &[7, 11, 19, 23],
    );
    output.project_row(ProjectedRow {
        kinds: [CellKind::Number; 3].into_iter(),
        values: [1.into(), 2.into(), 3.into()].into_iter(),
    });
    let graph = GraphColumns {
        state: (),
        destination: value,
        keys: GraphKeys::from(keys),
        endpoints: [CellKind::Number; 2],
    };
    output.emit_partitioned(
        graph.keys.as_ref().iter().map(|cursor| cursor.at(1.into())),
        &[CellKind::Number],
        graph.endpoints,
        42.into(),
        47.into(),
    );
}

fn check_words(
    row: ProjectedRow<
        impl ExactSizeIterator<Item = CellKind>,
        impl ExactSizeIterator<Item = CellWord>,
    >,
    expected: &[u64],
) {
    assert_eq!(row.values.len(), expected.len());
    assert_eq!(
        row.kinds.collect::<Vec<_>>(),
        vec![CellKind::Number; expected.len()]
    );
    assert_eq!(row.values.map(u64::from).collect::<Vec<_>>(), expected);
}

fn check_partitions(keys: &[impl ColumnReadServicePort]) {
    let mut index = Partitions::default();
    assert_eq!(
        Option::<RowNumber>::from(PartitionProbe(&index, keys, &[5.into()])),
        None
    );
    assert_eq!(
        RowNumber::from(PartitionRow(&mut index, keys, 1.into())),
        1.into()
    );
    assert_eq!(
        RowNumber::from(PartitionRow(&mut index, keys, 0.into())),
        0.into()
    );
    assert_eq!(
        Option::<RowNumber>::from(PartitionProbe(&index, keys, &[5.into()])),
        Some(0.into())
    );
    assert_eq!(
        Option::<RowNumber>::from(PartitionProbe(&index, keys, &[11.into()])),
        Some(1.into())
    );
    assert_eq!(
        Option::<RowNumber>::from(PartitionProbe(&index, keys, &[99.into()])),
        None
    );
}

/// Expose a two-column reader in reverse order, observing actual cursor opens.
struct ReversedPair<T> {
    source: T,
    opened: Cell<usize>,
}

impl<T: TableColumnsServicePort> StoredReadServicePort for ReversedPair<T> {
    fn width(&self) -> Count {
        self.source.width()
    }
    fn rows(&self) -> RowCount {
        self.source.rows()
    }
    fn kind(&self, column: ColumnNumber) -> CellKind {
        self.source.kind((1 - u32::from(column)).into())
    }
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        self.column(column).at(row)
    }
}

impl<T: TableColumnsServicePort> TableColumnsServicePort for ReversedPair<T> {
    type Cursor<'a>
        = T::Cursor<'a>
    where
        Self: 'a;
    fn column(&self, column: ColumnNumber) -> Self::Cursor<'_> {
        self.opened.set(self.opened.get() + 1);
        self.source.column((1 - u32::from(column)).into())
    }
}

#[test]
fn selected_reader_controls_cell_order_and_opens_only_consumed_columns() {
    let shape = crate::test_dispatch::numeric_shape(2);
    let table = TestTable::from_rows(&shape, &[&[13, 5], &[7, 11]]);
    let reader = ReversedPair {
        source: table.reader(),
        opened: Cell::default(),
    };
    let mut columns = reader.batches();
    assert_eq!(reader.opened.get(), 0);
    assert_eq!(
        columns.next().unwrap().map(u64::from).collect::<Vec<_>>(),
        [5, 11]
    );
    assert_eq!(reader.opened.get(), 1);
    let first = reader.cursors(&[0.into()]);
    assert_eq!(first[0].at(1.into()), 11.into());
    assert_eq!(reader.opened.get(), 2);
    let mut output = TestWriter::new(&shape);
    let opened = reader.all_columns().unwrap();
    assert_eq!(reader.opened.get(), 4);
    output.project_row(ProjectedRow::from((&opened, 1.into())));
    output.project_row(ProjectedRow::from((&opened, 0.into())));
    assert_eq!(output.finish().rows_as_words(), [[11, 7], [5, 13]]);
    assert_eq!(reader.opened.get(), 4);
}
