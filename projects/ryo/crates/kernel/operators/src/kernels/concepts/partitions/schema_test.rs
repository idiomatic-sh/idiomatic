//! Verify graph partition deduplication, lookup, and partitioned row emission.
use super::schema::{GraphColumns, Partitions};
use crate::kernels::concepts::columns::schema::OpenedColumns;
use crate::kernels::concepts::partitions::schema::{PartitionBucket, PartitionProbe, PartitionRow};
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::row_output::interface::RowOutputServicePort as _;
use crate::test_tables::{Store, TestTable};
use ryo_table::table::schema::Shape;
use ryo_table::table::types::RowNumber;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;

#[test]
fn enters_looks_up_and_emits_partitioned_graph_rows() {
    let shape = Shape::from(vec![
        ShapeColumn {
            name: String::from("part").into(),
            kind: CellKind::Number,
        },
        ShapeColumn {
            name: String::from("to").into(),
            kind: CellKind::Node,
        },
    ]);
    let table = TestTable::from_rows(&shape, &[&[10, 1], &[20, 2], &[10, 3]]);
    let reader = table.reader();
    let mut opened = OpenedColumns::default();
    let keys = reader.bind_columns(&mut opened, &[0.into()]);
    let mut partitions = Partitions::default();
    assert_eq!(
        {
            let PartitionBucket { slot, candidate } =
                PartitionBucket::from(PartitionRow(&mut partitions, keys.as_ref(), 0.into()));
            slot.or_insert(candidate).get().first
        },
        0.into()
    );
    assert_eq!(
        {
            let PartitionBucket { slot, candidate } =
                PartitionBucket::from(PartitionRow(&mut partitions, keys.as_ref(), 1.into()));
            slot.or_insert(candidate).get().first
        },
        1.into()
    );
    assert_eq!(
        {
            let PartitionBucket { slot, candidate } =
                PartitionBucket::from(PartitionRow(&mut partitions, keys.as_ref(), 2.into()));
            slot.or_insert(candidate).get().first
        },
        0.into()
    );
    assert_eq!(
        Option::<RowNumber>::from(PartitionProbe(&partitions, keys.as_ref(), &[10.into()])),
        Some(0.into())
    );
    assert_eq!(
        Option::<RowNumber>::from(PartitionProbe(&partitions, keys.as_ref(), &[99.into()])),
        None
    );

    let columns = GraphColumns {
        destination: reader.column(1.into()),
        keys,
        endpoints: [CellKind::Node, CellKind::Node],
    };
    let out_shape = Shape::from(vec![
        ShapeColumn {
            name: String::from("part").into(),
            kind: CellKind::Number,
        },
        ShapeColumn {
            name: String::from("from").into(),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: String::from("to").into(),
            kind: CellKind::Node,
        },
    ]);
    let mut store = Store::<false>::default();
    let prepared = store.prepare(&out_shape);
    let mut writer = store.write(&prepared, 1.into());
    writer.emit_partitioned(&columns, &[CellKind::Number], 0.into(), 5.into(), 8.into());
    assert_eq!(
        ryo_table::table_write::interface::TableWriteServicePort::finish(writer).rows_as_words(),
        vec![vec![10, 5, 8]]
    );

    partitions.groups.clear();
    assert_eq!(
        Option::<RowNumber>::from(PartitionProbe(
            &partitions,
            columns.keys.as_ref(),
            &[10.into()]
        )),
        None
    );
}
