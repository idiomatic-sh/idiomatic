//! Verify temporary table writers and empty source allocation.
use super::interface::WritersServicePort as _;
use crate::kernels::concepts::keyed::schema::NullKeyPolicy;
use crate::kernels::concepts::projection_writer::interface::ProjectionWriterServicePort;
use crate::operator_catalog::concepts::columns::interface::RowWriteServicePort;
use crate::run::concepts::worker_output::interface::WorkerOutputServicePort;
use crate::run::concepts::worker_output::types::WrittenTable;
use crate::run::concepts::writer_store::interface::WriterStoreServicePort;
use crate::run::types::{WorkerStorage, WriterSlot};
use crate::test_dispatch;
use crate::test_tables::{PORTS, PortCall, Store, TestTable};
use crate::{operator_catalog::errors::OperatorFault, run::types::FileBuffers};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::table_fill::interface::TableFillServicePort as _;
use ryo_table::table_write::interface::TableWriteServicePort;

#[test]
fn allocates_temporary_and_empty_tables() {
    let mut buffers = FileBuffers::from(Store::<false>::default());
    let shape = Shape::from(vec![ShapeColumn {
        name: String::from("id").into(),
        kind: CellKind::Node,
    }]);
    let mut writer = buffers
        .store
        .temporary_writer(
            &mut buffers.scratch,
            WriterSlot::Output(0.into()),
            &shape,
            1.into(),
        )
        .expect("temporary writer");
    TableWriteServicePort::row(&mut writer, &[42.into()]);
    let table = writer.finish();
    assert_eq!(table.rows_as_words(), vec![vec![42]]);

    let empty = buffers
        .store
        .empty_source(&mut buffers.scratch, 0.into(), &shape)
        .expect("empty source");
    assert_eq!(usize::from(empty.rows()), 0);
}

#[test]
fn deduplicates_prepared_shapes_across_many_plan_nodes_and_sources() {
    let mut buffers = FileBuffers::from(Store::<false>::default());
    let shape_a = Shape::from(vec![ShapeColumn {
        name: String::from("id").into(),
        kind: CellKind::Node,
    }]);
    let shape_b = Shape::from(vec![
        ShapeColumn {
            name: String::from("id").into(),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: String::from("name").into(),
            kind: CellKind::Symbol,
        },
    ]);
    for idx in 0_u32..32_u32 {
        let shape = if idx % 2 == 0 { &shape_a } else { &shape_b };
        let _w = buffers
            .store
            .temporary_writer(
                &mut buffers.scratch,
                WriterSlot::Output(idx.into()),
                shape,
                0.into(),
            )
            .expect("output writer");
        let _s = buffers
            .store
            .temporary_writer(&mut buffers.scratch, WriterSlot::Source, shape, 0.into())
            .expect("source writer");
    }
    assert_eq!(
        buffers.scratch.prepared_shapes.len(),
        2,
        "identical canonical shapes across 32 nodes and sources must prepare only once each"
    );
}

#[test]
fn finish_lazy_discards_only_partial_tables_and_preserves_the_write_fault() {
    let kit = Recorder::default();
    let writers = super::factory::new(kit.clone());
    let mut store = Store::<true>::default();
    let shape = test_dispatch::numeric_shape(1);
    for written in [false, true] {
        for outcome in [Ok(()), Err(OperatorFault::DuplicateOrder)] {
            check(
                writers.output(&mut store, &shape, 1.into()),
                written,
                outcome,
            );
        }
    }
    let snapshot = kit.snapshot().expect("finalized writers closed");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    let measured = &points["ryo_operators::run::concepts::writers::service::finish_lazy"];
    assert_eq!(measured.calls, 4);
    assert_eq!(measured.outcomes["Failed"], 2);
    assert_eq!(measured.outcomes["Succeeded"], 2);
}

#[test]
fn projection_batches_share_the_same_lazy_output() {
    let mut store = Store::<false>::default();
    let shape = test_dispatch::numeric_shape(2);
    let writers = super::factory::new(Off);
    let unopened = writers.output(&mut store, &shape, 2.into());
    assert!(matches!(
        unopened.finish_lazy(Ok(())).unwrap(),
        WrittenTable::Empty
    ));
    let mut writer = writers.output(&mut store, &shape, 2.into());
    check_projection(&mut writer);
    let result = Option::<TestTable>::from(writer.finish_lazy(Ok(())).unwrap()).unwrap();
    assert_eq!(result.rows_as_words(), [[13, 7], [11, 5]]);
}

fn check_projection(writer: &mut impl ProjectionWriterServicePort) {
    let mut left = writer.projection().take();
    let mut right = writer.projection().take();
    left.push(13.into());
    left.push(11.into());
    right.push(7.into());
    right.push(5.into());
    let sink = writer.projection();
    sink.column(left);
    sink.column(right);
}

fn check(
    mut writer: impl WorkerOutputServicePort<Table = TestTable>,
    written: bool,
    outcome: Result<(), OperatorFault>,
) {
    let _prior = PORTS.replace(Some(Vec::new()));
    if written {
        RowWriteServicePort::row(&mut writer, &[42.into()]);
    }
    let result = writer.finish_lazy(outcome.clone());
    let trace = PORTS.take().expect("table release trace");
    if written && outcome == Err(OperatorFault::DuplicateOrder) {
        assert!(matches!(trace.as_slice(), [PortCall::Release(_)]));
    } else {
        assert_eq!(trace, Vec::<PortCall>::new());
    }
    assert_eq!(
        result.map(|table| Option::<TestTable>::from(table).map(|rows| rows.rows_as_words())),
        outcome.map(|()| written.then(|| vec![vec![42]]))
    );
}

#[test]
fn materialized_outputs_open_empty_tables_only_on_success() {
    let writers = super::factory::new(Off);
    let mut store = Store::<true>::default();
    let shape = test_dispatch::numeric_shape(1);
    for written in [false, true] {
        for outcome in [Ok(()), Err(OperatorFault::DuplicateOrder)] {
            let mut writer = writers.output(&mut store, &shape, 1.into());
            if written {
                check_rows(&mut writer, &shape);
            } else {
                let empty = TestTable::from_rows(&shape, &[]);
                writer.append(&empty.reader());
                writer.gather(&empty.reader(), &[], &[0.into()]);
            }
            let _prior = PORTS.replace(Some(Vec::new()));
            let result = writer.finish_lazy_table(outcome.clone());
            let trace = PORTS.take().expect("release trace");
            if written && outcome == Err(OperatorFault::DuplicateOrder) {
                assert!(matches!(trace.as_slice(), [PortCall::Release(_)]));
            } else {
                assert_eq!(trace, Vec::<PortCall>::new());
            }
            assert_eq!(
                result.map(|table| table.rows_as_words()),
                outcome.map(|()| if written {
                    vec![vec![9], vec![1], vec![3], vec![1]]
                } else {
                    Vec::new()
                })
            );
        }
    }
}

fn check_rows(writer: &mut impl RowWriteServicePort, shape: &Shape) {
    let source = TestTable::from_rows(shape, &[&[3], &[1]]);
    writer.row(&[9.into()]);
    writer.gather(&source.reader(), &[1.into()], &[0.into()]);
    writer.append(&source.reader());
}

#[test]
fn prepared_outputs_require_a_slot_and_reuse_it_for_gathered_keys() {
    let FileBuffers {
        mut store,
        mut scratch,
    } = FileBuffers::from(Store::<true>::default());
    check_store(&mut store, &mut scratch);
}

fn check_store(
    store: &mut impl WriterStoreServicePort<Table = TestTable, Prepared = Shape>,
    scratch: &mut WorkerStorage<TestTable, Shape>,
) {
    let shape = test_dispatch::numeric_shape(1);
    let node = 2.into();
    assert!(matches!(
        store.writer(scratch, node, 1.into()),
        Err(OperatorFault::NotRun)
    ));
    let slot = store.ensure_output_slot(scratch, WriterSlot::Output(node), &shape);
    assert_eq!(
        slot,
        store.ensure_output_slot(scratch, WriterSlot::Source, &shape)
    );
    assert_eq!(
        store.prepared_shape(scratch, node).unwrap().as_ref(),
        shape.as_ref()
    );
    let mut writer = store.writer(scratch, node, 2.into()).unwrap();
    TableWriteServicePort::row(&mut writer, &[8.into()]);
    TableWriteServicePort::row(&mut writer, &[4.into()]);
    let source = store.finish_output(writer, Ok(())).unwrap();
    let reader = store.read(&source);
    let column = 0.into();
    let keys = store.each_key(&source, column);
    let sorted = store
        .gather_keys(scratch, &shape, &reader, column, keys)
        .unwrap();
    assert_eq!(sorted.rows_as_words(), [[4], [8]]);
    let ordered_keys = store.each_key(&source, column);
    let original = store
        .gather_keys_ordered(
            scratch,
            &shape,
            &reader,
            column,
            ordered_keys,
            NullKeyPolicy::KeepNull,
        )
        .unwrap();
    assert_eq!(original.rows_as_words(), [[8], [4]]);
    let temp = store
        .temporary_writer(scratch, WriterSlot::Source, &shape, 0.into())
        .unwrap();
    assert_eq!(usize::from(temp.finish().rows()), 0);
    let empty = store.empty_source(scratch, node, &shape).unwrap();
    assert_eq!(usize::from(empty.rows()), 0);
    assert_eq!(scratch.temporaries.len(), 1);
    assert_eq!(scratch.prepared_shapes.len(), 1);
}
