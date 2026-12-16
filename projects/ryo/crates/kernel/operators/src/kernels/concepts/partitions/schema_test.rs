//! Verify graph partition deduplication, lookup, and partitioned row emission.
use super::schema::{GraphColumns, PartitionGroup, PartitionHash, Partitions};
use crate::kernels::concepts::columns::schema::OpenedColumns;
use crate::kernels::concepts::graph_output::interface::GraphOutputServicePort as _;
use crate::kernels::concepts::graph_read_binding::types::GraphKeys;
use crate::kernels::concepts::partitions::schema::{PartitionProbe, PartitionRow};
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::test_tables::{Store, TestTable};
use ryo_table::column_read::interface::ColumnReadServicePort as _;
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
    let empty = reader.bind_columns(&mut opened, &[]);
    assert_eq!(
        RowNumber::from(PartitionRow(&mut partitions, empty.as_ref(), 2.into())),
        0.into()
    );
    assert_eq!(
        Option::<RowNumber>::from(PartitionProbe(&partitions, empty.as_ref(), &[])),
        Some(0.into())
    );
    assert!(partitions.groups.is_empty());
    assert_eq!(
        RowNumber::from(PartitionRow(&mut partitions, keys.as_ref(), 0.into())),
        0.into()
    );
    assert_eq!(
        RowNumber::from(PartitionRow(&mut partitions, keys.as_ref(), 1.into())),
        1.into()
    );
    assert_eq!(
        RowNumber::from(PartitionRow(&mut partitions, keys.as_ref(), 2.into())),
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
        state: (),
        destination: reader.column(1.into()),
        keys: GraphKeys::from(keys),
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
    writer.emit_partitioned(
        columns
            .keys
            .as_ref()
            .iter()
            .map(|cursor| cursor.at(0.into())),
        &[CellKind::Number],
        columns.endpoints,
        5.into(),
        8.into(),
    );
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

#[test]
fn colliding_hashes_still_compare_every_partition_column() {
    let shape = crate::test_dispatch::numeric_shape(2);
    for decoy in [[4, 7], [3, 9]] {
        let table = TestTable::from_rows(&shape, &[&decoy, &[4, 9], &[4, 9]]);
        let reader = table.reader();
        let mut opened = OpenedColumns::default();
        let keys = reader.bind_columns(&mut opened, &[0.into(), 1.into()]);
        let columns = keys.as_ref();
        let mut partitions = Partitions::default();
        // Put row zero in the incoming key's bucket to force a full hash collision.
        let hash = PartitionHash::from_iter([4.into(), 9.into()]);
        let _entry = partitions.groups.insert_unique(
            hash.0,
            PartitionGroup {
                hash,
                first: 0.into(),
            },
            |entry| entry.hash.0,
        );
        assert_eq!(
            RowNumber::from(PartitionRow(&mut partitions, columns, 1.into())),
            1.into()
        );
        assert_eq!(
            RowNumber::from(PartitionRow(&mut partitions, columns, 2.into())),
            1.into()
        );
        assert_eq!(partitions.groups.len(), 2);
        assert!(partitions.groups.iter().all(|group| group.hash == hash));
        assert_eq!(
            Option::<RowNumber>::from(PartitionProbe(&partitions, columns, &[4.into(), 9.into()])),
            Some(1.into())
        );
    }
}
