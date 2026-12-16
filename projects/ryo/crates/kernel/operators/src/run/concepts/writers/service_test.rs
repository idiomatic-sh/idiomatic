//! Verify temporary table writers and empty source allocation.
use super::interface::WritersServicePort;
use crate::kernels::concepts::projection_writer::interface::ProjectionWriterServicePort as _;
use crate::operator_catalog::concepts::columns::interface::RowWriteServicePort;
use crate::run::concepts::writer_store::interface::WriterStoreServicePort as _;
use crate::run::types::WriterSlot;
use crate::test_tables::{PORTS, PortCall, Store};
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
    let kernels = crate::test_kernels::worker(ryo_symbols::factory::new(Off), kit.clone());
    check(&kernels);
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
    let shape = crate::test_dispatch::numeric_shape(2);
    let mut writer = store.lazy_writer_from(&shape, 2.into());
    assert!(writer.inner.is_none());
    let mut left = writer.projection().take();
    let mut right = writer.projection().take();
    left.push(13.into());
    left.push(11.into());
    right.push(7.into());
    right.push(5.into());
    let sink = writer.projection();
    sink.column(left);
    sink.column(right);
    let worker = crate::test_kernels::worker(ryo_symbols::factory::new(Off), Off);
    let result = worker.finish_lazy(writer, Ok(())).unwrap().unwrap();
    assert_eq!(result.rows_as_words(), [[13, 7], [11, 5]]);
}

fn check(writers: &impl WritersServicePort) {
    let mut store = Store::<true>::default();
    let shape = Shape::from(vec![ShapeColumn {
        name: String::from("id").into(),
        kind: CellKind::Node,
    }]);
    for written in [false, true] {
        for outcome in [Ok(()), Err(OperatorFault::DuplicateOrder)] {
            let _prior = PORTS.replace(Some(Vec::new()));
            let mut writer = store.lazy_writer_from(&shape, 1.into());
            if written {
                RowWriteServicePort::row(&mut writer, &[42.into()]);
            }
            let result = writers.finish_lazy(writer, outcome.clone());
            let trace = PORTS.take().expect("table release trace");
            if written && outcome == Err(OperatorFault::DuplicateOrder) {
                assert!(matches!(trace.as_slice(), [PortCall::Release(_)]));
            } else {
                assert_eq!(trace, Vec::<PortCall>::new());
            }
            assert_eq!(
                result.map(|table| table.map(|rows| rows.rows_as_words())),
                outcome.map(|()| written.then(|| vec![vec![42]]))
            );
        }
    }
}
