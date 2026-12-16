//! A borrowed producer survives replacement and cleanup.
use super::super::super::interface::InputsServicePort;
use crate::kernels::types::Evaluation;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::input_reader::interface::InputReaderServicePort as _;
use crate::run::concepts::inputs::types::ResolvedInput;
use crate::run::interface::RunServicePort as _;
use crate::run::types::{NodeTable, TestFrame};
use crate::test_tables::TestTable;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use instrumentation::Off;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use std::cell::OnceCell;

#[test]
fn a_completed_producer_remains_readable_after_replacement_and_cleanup() {
    check(&super::super::super::factory::new(
        Off,
        crate::run::concepts::native_tables::factory::new(Off),
    ));
}

fn check<W>(service: &W)
where
    W: InputsServicePort,
{
    let mut work = crate::run::service_test::projections(&[&[7], &[11]]);
    let producer = 0.into();
    let TestFrame { driver, buffers } = work.worker.split_frame();
    let mut run = Evaluation {
        driver,
        program: &work.plan,
        node: work.node,
        buffers,
        inputs: &mut work.input,
        resources: &mut work.context,
        excluded: None,
        frame_slots: &[const { OnceCell::new() }; 2],
        primary_reader: None,
        rows_in: 3_u64.into(),
        output: NodeTable::Absent,
    };
    let slot = OnceCell::new();
    let Ok(ResolvedInput::Node(producer_id)) =
        W::Reader::from((service, &mut run)).resolve_input(work.node, 0.into(), &slot)
    else {
        panic!("the second projection must request the first")
    };
    assert_eq!(producer_id, producer);
    assert_eq!(
        W::Reader::from((service, &mut run)).open_node_input(work.node, 0.into(), producer, &slot),
        Err(OperatorFault::NotRun)
    );
    assert!(slot.get().is_none());
    assert_eq!(u64::from(run.rows_in), 3);
    let shape = &work.plan.as_ref().nodes[1].source_shapes[0];
    run.buffers.seed(producer, run.inputs.tables[0].clone());
    let expected_shape = Shape::from(vec![ShapeColumn {
        name: String::from("entity").into(),
        kind: CellKind::Node,
    }]);
    let expected = TestTable::from_rows(&expected_shape, &[&[7], &[11]]);
    assert_eq!(
        W::Reader::from((service, &mut run)).open_node_input(work.node, 0.into(), producer, &slot),
        Ok(expected.reader())
    );
    let reader = slot.get().unwrap().reader();
    assert_eq!(reader.rows(), 2.into());
    assert_eq!(reader.cell(1.into(), 0.into()), 11.into());
    assert_eq!(u64::from(run.rows_in), 5);
    run.buffers
        .seed(producer, TestTable::from_rows(shape, &[&[23]]));
    assert_eq!(
        W::Reader::from((service, &mut run)).open_node_input(work.node, 0.into(), producer, &slot),
        Err(OperatorFault::WrongBinding)
    );
    assert_eq!(u64::from(run.rows_in), 5);
    let fresh = OnceCell::new();
    let replacement = W::Reader::from((service, &mut run))
        .open_node_input(work.node, 0.into(), producer, &fresh)
        .unwrap();
    assert_eq!(u64::from(run.rows_in), 6);
    run.buffers.request_ended();
    assert_eq!(replacement.rows(), 1.into());
    assert_eq!(replacement.cell(0.into(), 0.into()), 23.into());
    assert_eq!(reader.cell(0.into(), 0.into()), 7.into());
}
