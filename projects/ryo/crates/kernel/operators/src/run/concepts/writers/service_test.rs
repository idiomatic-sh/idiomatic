//! Verify temporary table writers and empty source allocation.
use super::interface::{WriterSessionServicePort, WritersServicePort};
use crate::frame_owner::types::FrameLoan;
use crate::kernels::concepts::projection_writer::interface::ProjectionWriterServicePort;
use crate::operands::types::NullKeyPolicy;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::concepts::row_write::schema::ProjectedRow;
use crate::run::concepts::worker_output::interface::WorkerOutputServicePort;
use crate::run::concepts::worker_output::types::WrittenTable;
use crate::run::concepts::writer_store::interface::WriterStoreServicePort;
use crate::run::types::{NodeTable, PreparedShapeId, TableHandle, WriterSlot};
use crate::test_dispatch;
use crate::test_tables::{PORTS, PortCall, Store, TestTable};
use crate::{operator_catalog::errors::OperatorFault, run::types::FileBuffers};
use instrumentation::Off;
use std::sync::Arc;

use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::RowCount;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::table_fill::interface::TableFillServicePort as _;
use ryo_table::table_write::interface::TableWriteServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

mod recording;

/// Borrow the selected preparation worker for a single fixture.
pub(crate) fn session<'a, W, S>(worker: &'a W, buffers: &'a mut FileBuffers<S>) -> W::Session<'a, S>
where
    W: WritersServicePort,
    S: Tables,
{
    W::Session::from((worker, FrameLoan(&mut *buffers)))
}

/// Prepare the fixture output before testing the consuming kernel.
pub(crate) fn prepare<S: Tables>(
    buffers: &mut FileBuffers<S>,
    slot: WriterSlot,
    shape: &Shape,
) -> PreparedShapeId {
    session(&super::factory::new(Off), buffers).ensure_output_slot(slot, shape)
}

fn output<'a, W, S>(
    writers: &'a W,
    store: &'a mut S,
    shape: &'a S::Prepared,
    room: RowCount,
) -> W::Writer<'a, S>
where
    W: WritersServicePort,
    S: Tables,
{
    W::Writer::from((writers, store, shape, room))
}

#[test]
fn allocates_temporary_and_empty_tables() {
    let mut buffers = FileBuffers::from(Store::<false>::default());
    let writers = super::factory::new(Off);
    let shape = Shape::from(vec![ShapeColumn {
        name: String::from("id").into(),
        kind: CellKind::Node,
    }]);
    let mut writer = session(&writers, &mut buffers)
        .temporary_writer(WriterSlot::Output(0.into()), &shape, 1.into())
        .expect("temporary writer");
    TableWriteServicePort::row(&mut writer, &[42.into()]);
    let table = writer.finish();
    assert_eq!(table.rows_as_words(), vec![vec![42]]);

    let empty = session(&writers, &mut buffers)
        .empty_source(0.into(), &shape)
        .expect("empty source");
    assert_eq!(usize::from(empty.rows()), 0);
}

#[test]
fn deduplicates_prepared_shapes_across_many_plan_nodes_and_sources() {
    let mut buffers = FileBuffers::from(Store::<false>::default());
    let writers = super::factory::new(Off);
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
        let _w = session(&writers, &mut buffers)
            .temporary_writer(WriterSlot::Output(idx.into()), shape, 0.into())
            .expect("output writer");
        let _s = session(&writers, &mut buffers)
            .temporary_writer(WriterSlot::Source, shape, 0.into())
            .expect("source writer");
    }
    assert_eq!(
        buffers.scratch.prepared_shapes.len(),
        2,
        "identical canonical shapes across 32 nodes and sources must prepare only once each"
    );
}

#[test]
fn projection_batches_share_the_same_lazy_output() {
    let mut store = Store::<false>::default();
    let shape = test_dispatch::numeric_shape(2);
    let writers = super::factory::new(Off);
    let unopened = output(&writers, &mut store, &shape, 2.into());
    assert!(matches!(
        unopened.finish_lazy(Ok(())).unwrap(),
        WrittenTable::Empty
    ));
    let mut writer = output(&writers, &mut store, &shape, 2.into());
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

fn check_publication(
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
    let shape = test_dispatch::numeric_shape(1);
    let expected = match (written, outcome) {
        (false, Ok(())) => Ok(None),
        (true, Ok(())) => Ok(Some(TestTable::from_rows(&shape, &[&[42]]))),
        (_, Err(fault)) => Err(fault),
    };
    assert_eq!(result.map(Option::<TestTable>::from), expected);
}

#[test]
fn materialized_outputs_open_empty_tables_only_on_success() {
    let writers = super::factory::new(Off);
    let mut store = Store::<true>::default();
    let shape = test_dispatch::numeric_shape(1);
    for written in [false, true] {
        for outcome in [Ok(()), Err(OperatorFault::DuplicateOrder)] {
            let mut writer = output(&writers, &mut store, &shape, 1.into());
            if written {
                check_rows(&mut writer, &shape);
            } else {
                let empty = TestTable::from_rows(&shape, &[]);
                writer.append(empty.reader().batches(), empty.rows());
                writer.gather(empty.reader().gathered(&[], &[0.into()]), 0_usize.into());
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
                result,
                outcome.map(|()| if written {
                    TestTable::from_rows(&shape, &[&[9], &[1], &[3], &[1]])
                } else {
                    TestTable::from_rows(&shape, &[])
                })
            );
        }
    }
}

fn check_rows(writer: &mut impl RowWriteServicePort, shape: &Shape) {
    let source = TestTable::from_rows(shape, &[&[3], &[1]]);
    writer.row(&[9.into()]);
    writer.gather(
        source.reader().gathered(&[1.into()], &[0.into()]),
        1_usize.into(),
    );
    writer.append(source.reader().batches(), source.rows());
}

#[test]
fn prepared_outputs_require_a_slot_and_reuse_it_for_gathered_keys() {
    let writers = super::factory::new(Off);
    check_store(&writers, &mut FileBuffers::from(Store::<true>::default()));
    check_store(
        &writers,
        &mut FileBuffers::from(Store::<true, true>::default()),
    );
}

fn check_store<W: WritersServicePort, S>(writers: &W, buffers: &mut FileBuffers<S>)
where
    S: WriterStoreServicePort<Table = TestTable, Prepared = Shape>,
{
    let shape = test_dispatch::numeric_shape(2);
    let node = 2.into();
    assert!(matches!(
        W::Session::from((writers, FrameLoan(&mut *buffers))).writer(node, 1.into()),
        Err(OperatorFault::NotRun)
    ));
    assert_eq!(
        W::Session::from((writers, FrameLoan(&mut *buffers))).prepared_shape(node),
        Err(OperatorFault::NotRun)
    );
    {
        let mut session = W::Session::from((writers, FrameLoan(&mut *buffers)));
        let slot = session.ensure_output_slot(WriterSlot::Output(node), &shape);
        assert_eq!(slot, PreparedShapeId(0));
        assert_eq!(
            session.ensure_output_slot(WriterSlot::Source, &shape),
            PreparedShapeId(0)
        );
        assert_eq!(session.prepared_shape(node), Ok(PreparedShapeId(0)));
    }
    assert_eq!(buffers.scratch.prepared_shapes.len(), 1);
    assert_eq!(buffers.scratch.prepared_shapes[0].as_ref(), shape.as_ref());
    let mut writer = W::Session::from((writers, FrameLoan(&mut *buffers)))
        .writer(node, 5.into())
        .unwrap();
    // Distinct payloads expose reordering inside one key. Key 6 is not requested.
    TableWriteServicePort::row(&mut writer, &[11.into(), 8.into()]);
    TableWriteServicePort::row(&mut writer, &[12.into(), 4.into()]);
    TableWriteServicePort::row(&mut writer, &[13.into(), 6.into()]);
    TableWriteServicePort::row(&mut writer, &[14.into(), 8.into()]);
    TableWriteServicePort::row(&mut writer, &[15.into(), u64::MAX.into()]);
    let source = buffers.store.finish_output(writer, Ok(())).unwrap();
    assert_eq!(
        source.rows_as_words(),
        [[11, 8], [12, 4], [13, 6], [14, 8], [15, u64::MAX]]
    );
    check_gathered_rows(writers, buffers, &shape, &source);
    check_store_publication(writers, buffers, &shape);
}

fn check_gathered_rows<W: WritersServicePort, S>(
    writers: &W,
    buffers: &mut FileBuffers<S>,
    shape: &Shape,
    source: &TestTable,
) where
    S: WriterStoreServicePort<Table = TestTable, Prepared = Shape>,
{
    let reader = buffers.store.read(source);
    let probe = TestTable::from_rows(shape, &[&[0, 8], &[0, 4], &[0, 9], &[0, 8], &[0, u64::MAX]]);
    let column = 1.into();
    {
        let grouped = buffers.store.each_key(&probe, column);
        let kept = buffers.store.each_key(&probe, column);
        let filtered = buffers.store.each_key(&probe, column);
        let mut session = W::Session::from((writers, FrameLoan(&mut *buffers)));
        assert_eq!(
            session.gather_keys(shape, &reader, column, grouped),
            Ok(TestTable::from_rows(
                shape,
                &[&[12, 4], &[11, 8], &[14, 8], &[15, u64::MAX]]
            ))
        );
        assert_eq!(
            session.gather_keys_ordered(shape, &reader, column, kept, NullKeyPolicy::KeepNull),
            Ok(TestTable::from_rows(
                shape,
                &[&[11, 8], &[12, 4], &[14, 8], &[15, u64::MAX]]
            ))
        );
        assert_eq!(
            session.gather_keys_ordered(shape, &reader, column, filtered, NullKeyPolicy::SkipNull),
            Ok(TestTable::from_rows(shape, &[&[11, 8], &[12, 4], &[14, 8]]))
        );
    }

    // A stale source slot must refuse both gather paths, even after successful reads.
    // Only the source lookup is stale. The node still points at its prepared shape.
    let slot = buffers.scratch.shape_index.get_mut(shape.as_ref()).unwrap();
    let valid = *slot;
    *slot = PreparedShapeId(buffers.scratch.prepared_shapes.len());
    let retained = buffers.scratch.temporaries.len();
    let prior = PORTS.replace(Some(Vec::new()));
    let stale = buffers.store.each_key(&probe, column);
    assert_eq!(
        W::Session::from((writers, FrameLoan(&mut *buffers)))
            .gather_keys(shape, &reader, column, stale),
        Err(OperatorFault::NotRun)
    );
    assert_eq!(buffers.scratch.temporaries.len(), retained);
    let ordered = buffers.store.each_key(&probe, column);
    assert_eq!(
        W::Session::from((writers, FrameLoan(&mut *buffers))).gather_keys_ordered(
            shape,
            &reader,
            column,
            ordered,
            NullKeyPolicy::KeepNull
        ),
        Err(OperatorFault::NotRun)
    );
    assert_eq!(buffers.scratch.temporaries.len(), retained);
    assert_eq!(PORTS.replace(prior).unwrap(), Vec::<PortCall>::new());
    *buffers.scratch.shape_index.get_mut(shape.as_ref()).unwrap() = valid;
    // The failed gathers must leave no stale row positions in the next probe.
    let retry = TestTable::from_rows(shape, &[&[0, 6]]);
    let keys = buffers.store.each_key(&retry, column);
    assert_eq!(
        W::Session::from((writers, FrameLoan(&mut *buffers)))
            .gather_keys(shape, &reader, column, keys),
        Ok(TestTable::from_rows(shape, &[&[13, 6]]))
    );
}

fn check_store_publication<W: WritersServicePort, S>(
    writers: &W,
    buffers: &mut FileBuffers<S>,
    shape: &Shape,
) where
    S: WriterStoreServicePort<Table = TestTable, Prepared = Shape>,
{
    let node = 2.into();
    // Seed the only recyclable buffer so the failed writer's allocation is identifiable.
    let seed = TestTable::from_rows(shape, &[]);
    let recycled = Arc::as_ptr(seed.as_ref()).addr();
    buffers.store.release(seed);
    let mut failed = W::Session::from((writers, FrameLoan(&mut *buffers)))
        .writer(node, 1.into())
        .unwrap();
    TableWriteServicePort::row(&mut failed, &[93.into(), 8.into()]);
    let prior = PORTS.replace(Some(Vec::new()));
    assert_eq!(
        buffers
            .store
            .finish_output(failed, Err(OperatorFault::DuplicateOrder))
            .map(|table| table.rows_as_words()),
        Err(OperatorFault::DuplicateOrder)
    );
    assert_eq!(PORTS.replace(prior).unwrap(), [PortCall::Release(recycled)]);
    let mut retry = W::Session::from((writers, FrameLoan(&mut *buffers)))
        .writer(node, 1.into())
        .unwrap();
    TableWriteServicePort::row(&mut retry, &[17.into(), 4.into()]);
    let completed = buffers.store.finish_output(retry, Ok(())).unwrap();
    let NodeTable::Materialized(TableHandle::Owned(published)) =
        buffers.store.publish_output(Some(completed))
    else {
        panic!("the retry must publish an owned table");
    };
    assert_eq!(Arc::as_ptr(published.as_ref()).addr(), recycled);
    assert_eq!(published.rows_as_words(), [[17, 4]]);
    let temp = W::Session::from((writers, FrameLoan(&mut *buffers)))
        .temporary_writer(WriterSlot::Source, shape, 0.into())
        .unwrap();
    let unused = temp.finish();
    let address = Arc::as_ptr(unused.as_ref()).addr();
    let before_publish = PORTS.replace(Some(Vec::new()));
    assert!(matches!(
        buffers.store.publish_output(Some(unused)),
        NodeTable::Empty
    ));
    assert!(matches!(
        buffers.store.publish_output(None),
        NodeTable::Empty
    ));
    assert_eq!(
        PORTS.replace(before_publish).unwrap(),
        [PortCall::Read(address), PortCall::Release(address)]
    );
    let empty = W::Session::from((writers, FrameLoan(&mut *buffers)))
        .empty_source(node, shape)
        .unwrap();
    assert_eq!(usize::from(empty.rows()), 0);
    assert_eq!(usize::from(empty.width()), 2);
    assert_eq!(buffers.scratch.temporaries.len(), 1);
    assert!(Arc::ptr_eq(
        empty.as_ref(),
        buffers.scratch.temporaries[0].as_ref()
    ));

    // A stale output slot cannot publish a table or retain a partial source.
    let stale = 3.into();
    assert_eq!(
        buffers.scratch.prepared.insert(stale, PreparedShapeId(1)),
        None
    );
    assert_eq!(
        W::Session::from((writers, FrameLoan(&mut *buffers))).prepared_shape(stale),
        Err(OperatorFault::NotRun)
    );
    assert!(matches!(
        W::Session::from((writers, FrameLoan(&mut *buffers))).writer(stale, 1.into()),
        Err(OperatorFault::NotRun)
    ));
    assert!(matches!(
        W::Session::from((writers, FrameLoan(&mut *buffers))).temporary_writer(
            WriterSlot::Output(stale),
            shape,
            1.into()
        ),
        Err(OperatorFault::NotRun)
    ));
    assert!(matches!(
        W::Session::from((writers, FrameLoan(&mut *buffers))).empty_source(stale, shape),
        Err(OperatorFault::NotRun)
    ));
    assert_eq!(buffers.scratch.temporaries.len(), 1);
    assert_eq!(buffers.scratch.prepared_shapes.len(), 1);
}

#[test]
fn row_literals_distinguish_shape_order_and_every_cell() {
    let shape = test_dispatch::numeric_shape(2);
    let table = TestTable::from_rows(&shape, &[&[3, 5], &[7, 11]]);
    assert_eq!(table, [[3, 5], [7, 11]]);
    assert_ne!(table, [[3, 5]]);
    assert_ne!(table, [[3], [7]]);
    assert_ne!(table, [[3, 7], [5, 11]]);
    assert_ne!(table, [[3, 5], [7, 13]]);
    let empty = TestTable::from_rows(&shape, &[]);
    assert_eq!(empty, [[0; 2]; 0]);
    assert_ne!(empty, [[0; 1]; 0]);
    let mut fields = shape.as_ref().to_vec();
    fields.last_mut().unwrap().kind = CellKind::Node;
    let other_kind = TestTable::from_rows(&Shape::from(fields.clone()), &[&[3, 5], &[7, 11]]);
    assert_ne!(other_kind, [[3, 5], [7, 11]]);
    fields.last_mut().unwrap().kind = CellKind::Number;
    fields.swap(0, 1);
    let other_names = TestTable::from_rows(&Shape::from(fields), &[&[3, 5], &[7, 11]]);
    assert_ne!(other_names, [[3, 5], [7, 11]]);
}

#[test]
fn selected_writer_preserves_independent_publications_and_faults() {
    check(&super::factory::new(Off));
}

pub(crate) fn check<W>(service: &W)
where
    W: WritersServicePort,
{
    let mut buffers = FileBuffers::from(Store::<true>::default());
    let field = |name: &str, kind| {
        Shape::from(vec![ShapeColumn {
            name: String::from(name).into(),
            kind,
        }])
    };
    let id = field("id", CellKind::Node);
    let parent = field("parent", CellKind::Node);
    let symbol = field("id", CellKind::Symbol);
    let first = WriterSlot::Output(7.into());
    let second = WriterSlot::Output(4.into());
    let third = WriterSlot::Output(9.into());
    let prior = PORTS.replace(Some(Vec::new()));
    let mut session = W::Session::from((service, FrameLoan(&mut buffers)));
    assert_eq!(session.ensure_output_slot(first, &id), PreparedShapeId(0));
    assert_eq!(
        session.ensure_output_slot(second, &parent),
        PreparedShapeId(1)
    );
    assert_eq!(session.ensure_output_slot(first, &id), PreparedShapeId(0));
    assert_eq!(
        session.ensure_output_slot(WriterSlot::Source, &symbol),
        PreparedShapeId(2)
    );
    // A source shape must not bind a node until its own output is prepared.
    assert_eq!(session.prepared_shape(4.into()), Ok(PreparedShapeId(1)));
    assert_eq!(session.prepared_shape(9.into()), Err(OperatorFault::NotRun));
    assert_eq!(session.prepared_shape(4.into()), Ok(PreparedShapeId(1)));
    let writer = session.writer(7.into(), 0.into()).expect("prepared id");
    assert_eq!(writer.finish(), TestTable::from_rows(&id, &[]));
    let same_symbol = field("id", CellKind::Symbol);
    let mut next = W::Session::from((service, FrameLoan(&mut buffers)));
    assert_eq!(
        next.ensure_output_slot(third, &same_symbol),
        PreparedShapeId(2)
    );
    assert_eq!(next.prepared_shape(7.into()), Ok(PreparedShapeId(0)));
    assert_eq!(next.prepared_shape(9.into()), Ok(PreparedShapeId(2)));
    assert_eq!(next.prepared_shape(7.into()), Ok(PreparedShapeId(0)));
    assert_eq!(
        next.empty_source(9.into(), &symbol),
        Ok(TestTable::from_rows(&symbol, &[]))
    );
    let mut writer = next.writer(4.into(), 1.into()).expect("prepared parent");
    TableWriteServicePort::row(&mut writer, &[31.into()]);
    assert_eq!(writer.finish(), TestTable::from_rows(&parent, &[&[31]]));
    assert_eq!(PORTS.replace(prior).unwrap(), [PortCall::Prepare; 3]);
    assert_eq!(buffers.scratch.prepared_shapes, [id, parent, symbol]);
    check_lazy(service);

    // A fresh output with the same inputs separates each command from previous writes.
    let shape = test_dispatch::numeric_shape(2);
    let room = RowCount::from(2);
    let source = TestTable::from_rows(&shape, &[&[3, 5], &[7, 11]]);
    let reader = source.reader();

    let mut blank_store = Store::<true>::default();
    let blank = W::Writer::from((service, &mut blank_store, &shape, room));
    assert_eq!(blank.finish_lazy_table(Ok(())).unwrap(), [[0; 2]; 0]);

    let mut row_store = Store::<true>::default();
    let mut row = W::Writer::from((service, &mut row_store, &shape, room));
    row.row(&[13.into(), 17.into()]);
    assert_eq!(row.finish_lazy_table(Ok(())).unwrap(), [[13, 17]]);

    let mut projected_store = Store::<true>::default();
    let mut projected = W::Writer::from((service, &mut projected_store, &shape, room));
    projected.project_row(ProjectedRow {
        kinds: [CellKind::Number, CellKind::Number].into_iter(),
        values: [37.into(), 41.into()].into_iter(),
    });
    assert_eq!(projected.finish_lazy_table(Ok(())).unwrap(), [[37, 41]]);

    let mut gathered_store = Store::<true>::default();
    let mut gathered = W::Writer::from((service, &mut gathered_store, &shape, room));
    gathered.gather(
        reader.gathered(&[1.into(), 0.into()], &[1.into(), 0.into()]),
        2_usize.into(),
    );
    assert_eq!(
        gathered.finish_lazy_table(Ok(())).unwrap(),
        [[11, 7], [5, 3]]
    );

    let mut appended_store = Store::<true>::default();
    let mut appended = W::Writer::from((service, &mut appended_store, &shape, room));
    appended.append(reader.batches(), reader.rows());
    assert_eq!(
        appended.finish_lazy_table(Ok(())).unwrap(),
        [[3, 5], [7, 11]]
    );

    let mut rejected_store = Store::<true>::default();
    let mut rejected = W::Writer::from((service, &mut rejected_store, &shape, room));
    rejected.row(&[47.into(), 53.into()]);
    assert_eq!(
        rejected.finish_lazy_table(Err(OperatorFault::DuplicateOrder)),
        Err(OperatorFault::DuplicateOrder)
    );
    assert_eq!(rejected_store.pooled_tables(), 1);

    let mut failed_projection = Store::<true>::default();
    let mut projection = W::Writer::from((service, &mut failed_projection, &shape, room));
    projection.project_row(ProjectedRow {
        kinds: [CellKind::Number, CellKind::Number].into_iter(),
        values: [67.into(), 71.into()].into_iter(),
    });
    assert_eq!(
        projection.finish_lazy_table(Err(OperatorFault::WrongBinding)),
        Err(OperatorFault::WrongBinding)
    );
    assert_eq!(failed_projection.pooled_tables(), 1);

    let mut failed_gather = Store::<true>::default();
    let mut selection = W::Writer::from((service, &mut failed_gather, &shape, room));
    selection.gather(
        reader.gathered(&[0.into(), 1.into()], &[1.into(), 0.into()]),
        2_usize.into(),
    );
    assert_eq!(
        selection.finish_lazy_table(Err(OperatorFault::NotRun)),
        Err(OperatorFault::NotRun)
    );
    assert_eq!(failed_gather.pooled_tables(), 1);

    let mut failed_append = Store::<true>::default();
    let mut copy = W::Writer::from((service, &mut failed_append, &shape, room));
    copy.append(reader.batches(), reader.rows());
    assert_eq!(
        copy.finish_lazy_table(Err(OperatorFault::DuplicateOrder)),
        Err(OperatorFault::DuplicateOrder)
    );
    assert_eq!(failed_append.pooled_tables(), 1);

    let mut retry = W::Writer::from((service, &mut rejected_store, &shape, room));
    retry.row(&[59.into(), 61.into()]);
    assert_eq!(retry.finish_lazy_table(Ok(())).unwrap(), [[59, 61]]);
    assert_eq!(rejected_store.pooled_tables(), 0);
}

fn check_lazy<W>(service: &W)
where
    W: WritersServicePort,
{
    let mut store = Store::<true>::default();
    let shape = test_dispatch::numeric_shape(2);
    let room = RowCount::from(2);
    let source = TestTable::from_rows(&shape, &[&[3, 5], &[7, 11]]);
    let reader = source.reader();
    let empty = W::Writer::from((service, &mut store, &shape, room));
    let physical = empty.finish_lazy_table(Ok(()));
    assert_eq!(physical, Ok(TestTable::from_rows(&shape, &[])));
    let physical = physical.unwrap();
    assert_eq!(usize::from(physical.width()), 2);
    assert_eq!(usize::from(physical.rows()), 0);
    assert_eq!(store.pooled_tables(), 0);
    let seed = TestTable::from_rows(&shape, &[]);
    let allocation = Arc::as_ptr(seed.as_ref()).addr();
    store.release(seed);
    let prior = PORTS.replace(Some(Vec::new()));
    let mut partial = W::Writer::from((service, &mut store, &shape, room));
    partial.row(&[61.into(), 67.into()]);
    assert_eq!(
        partial.finish_lazy_table(Err(OperatorFault::WrongBinding)),
        Err(OperatorFault::WrongBinding)
    );
    assert_eq!(store.pooled_tables(), 1);
    let failed = W::Writer::from((service, &mut store, &shape, room));
    assert_eq!(
        failed
            .finish_lazy(Err(OperatorFault::NotRun))
            .map(Option::<TestTable>::from),
        Err(OperatorFault::NotRun)
    );
    assert_eq!(
        PORTS.replace(prior).unwrap(),
        [PortCall::Release(allocation)]
    );
    assert_eq!(store.pooled_tables(), 1);
    let mut rows = W::Writer::from((service, &mut store, &shape, room));
    rows.row(&[13.into(), 17.into()]);
    rows.project_row(ProjectedRow {
        kinds: [CellKind::Number, CellKind::Number].into_iter(),
        values: [37.into(), 41.into()].into_iter(),
    });
    let published = rows.finish_lazy_table(Ok(())).unwrap();
    assert_eq!(Arc::as_ptr(published.as_ref()).addr(), allocation);
    assert_eq!(store.pooled_tables(), 0);
    let expected = TestTable::from_rows(&shape, &[&[13, 17], &[37, 41]]);
    assert_eq!(published, expected);
    let mut gathered = W::Writer::from((service, &mut store, &shape, room));
    gathered.gather(
        reader.gathered(&[0.into(), 0.into()], &[1.into(), 0.into()]),
        2_usize.into(),
    );
    assert_eq!(
        gathered.finish_lazy_table(Ok(())),
        Ok(TestTable::from_rows(&shape, &[&[5, 3], &[5, 3]]))
    );
    let mut appended = W::Writer::from((service, &mut store, &shape, room));
    appended.append(reader.batches(), reader.rows());
    assert_eq!(
        appended.finish_lazy(Ok(())).map(Option::<TestTable>::from),
        Ok(Some(TestTable::from_rows(&shape, &[&[3, 5], &[7, 11]])))
    );
    let mut columns = W::Writer::from((service, &mut store, &shape, room));
    columns.projection().column(vec![19.into(), 23.into()]);
    columns.projection().column(vec![29.into(), 31.into()]);
    assert_eq!(
        columns.finish_lazy_table(Ok(())),
        Ok(TestTable::from_rows(&shape, &[&[19, 29], &[23, 31]]))
    );
    assert_eq!(published, expected);
}

#[test]
fn empty_append_retains_the_schema_for_physical_publication() {
    let writers = super::factory::new(Off);
    let mut store = Store::<false>::default();
    let shape = test_dispatch::numeric_shape(2);
    let empty = TestTable::from_rows(&shape, &[]);
    let mut rows = output(&writers, &mut store, &shape, empty.rows());
    rows.append(empty.reader().batches(), empty.rows());
    assert!(matches!(rows.finish_lazy(Ok(())), Ok(WrittenTable::Empty)));
    let batch = output(&writers, &mut store, &shape, empty.rows());
    let physical = batch.finish_lazy_table(Ok(())).unwrap();
    assert_eq!(usize::from(physical.rows()), 0);
    assert_eq!(usize::from(physical.width()), 2);
    assert_eq!(
        physical.names().collect::<Vec<_>>(),
        empty.names().collect::<Vec<_>>()
    );
}

#[test]
fn every_lazy_write_path_recycles_the_failed_output_before_retry() {
    check_recycling(&super::factory::new(Off));
}

fn check_recycling<W>(worker: &W)
where
    W: WritersServicePort,
{
    let mut store = Store::<true>::default();
    let shape = test_dispatch::numeric_shape(1);
    let seed = TestTable::from_rows(&shape, &[]);
    let address = Arc::as_ptr(seed.as_ref()).addr();
    store.release(seed);
    let source = TestTable::from_rows(&shape, &[&[23], &[47]]);
    let room = RowCount::from(2);
    let prior = PORTS.replace(Some(Vec::new()));

    let mut row = W::Writer::from((worker, &mut store, &shape, room));
    row.row(&[13.into()]);
    assert_eq!(
        row.finish_lazy_table(Err(OperatorFault::NotRun)),
        Err(OperatorFault::NotRun)
    );

    let mut projected = W::Writer::from((worker, &mut store, &shape, room));
    projected.project_row(ProjectedRow {
        kinds: [CellKind::Number].into_iter(),
        values: [19.into()].into_iter(),
    });
    assert_eq!(
        projected
            .finish_lazy(Err(OperatorFault::WrongBinding))
            .map(Option::<TestTable>::from),
        Err(OperatorFault::WrongBinding)
    );

    let mut appended = W::Writer::from((worker, &mut store, &shape, room));
    appended.append(source.reader().batches(), source.rows());
    assert_eq!(
        appended.finish_lazy_table(Err(OperatorFault::DuplicateOrder)),
        Err(OperatorFault::DuplicateOrder)
    );

    let mut gathered = W::Writer::from((worker, &mut store, &shape, room));
    gathered.gather(
        source.reader().gathered(&[1.into()], &[0.into()]),
        1_usize.into(),
    );
    assert_eq!(
        gathered
            .finish_lazy(Err(OperatorFault::NotRun))
            .map(Option::<TestTable>::from),
        Err(OperatorFault::NotRun)
    );

    let mut columns = W::Writer::from((worker, &mut store, &shape, room));
    columns.projection().column(vec![31.into()]);
    assert_eq!(
        columns.finish_lazy_table(Err(OperatorFault::WrongBinding)),
        Err(OperatorFault::WrongBinding)
    );

    // Each command must actually open the one reserved table and surrender it on failure.
    assert_eq!(
        PORTS.replace(prior).unwrap(),
        [PortCall::Release(address); 5]
    );
    assert_eq!(store.pooled_tables(), 1);
    let mut retry = W::Writer::from((worker, &mut store, &shape, room));
    retry.row(&[53.into()]);
    assert_eq!(
        retry.finish_lazy_table(Ok(())),
        Ok(TestTable::from_rows(&shape, &[&[53]]))
    );
    assert_eq!(store.pooled_tables(), 0);
}
