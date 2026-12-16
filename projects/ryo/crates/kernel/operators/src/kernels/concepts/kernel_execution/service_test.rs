//! A step can publish only to the execution frame with a prepared output.
use super::interface::KernelExecutionServicePort;
use crate::kernels::concepts::execution_policies::interface::ExecutionPoliciesServicePort as _;
use crate::kernels::service_test;
use crate::kernels::types::Evaluation;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::PlanInput;
use crate::run::concepts::writer_store::interface::WriterStoreServicePort as _;
use crate::run::interface::RunServicePort as _;
use crate::run::types::{NodeTable, TableHandle, WriterSlot};
use crate::test_tables::TestTable;
use crate::test_worker;
use instrumentation::Off;
use std::cell::OnceCell;

#[test]
fn only_the_prepared_worker_publishes_its_rows() {
    let (shape, project, _) = service_test::unary();
    let restore = |values: &[&[u64]]| {
        test_worker::restore(
            crate::builder::empty_tree(),
            ryo_symbols::factory::new(Off),
            &project,
            [PlanInput::Relation(0.into())],
            std::slice::from_ref(&shape),
            vec![TestTable::from_rows(&shape, values)],
            Off,
        )
        .unwrap()
    };
    let mut ready = restore(&[&[3], &[8], &[3]]);
    let mut missing = restore(&[&[42]]);
    let (driver, buffers) = ready.worker.split_frame();
    let _slot = buffers.store.ensure_output_slot(
        &mut buffers.scratch,
        WriterSlot::Output(ready.node),
        &shape,
    );
    let mut first = Evaluation {
        driver,
        program: &ready.plan,
        node: ready.node,
        buffers,
        inputs: &mut ready.input,
        resources: &mut ready.context,
        excluded: None,
        frame_slots: &[const { OnceCell::new() }; 2],
        primary_reader: None,
        rows_in: 0_u64.into(),
        output: NodeTable::Absent,
    };
    let (other_driver, other_buffers) = missing.worker.split_frame();
    let mut second = Evaluation {
        driver: other_driver,
        program: &missing.plan,
        node: missing.node,
        buffers: other_buffers,
        inputs: &mut missing.input,
        resources: &mut missing.context,
        excluded: None,
        frame_slots: &[const { OnceCell::new() }; 2],
        primary_reader: None,
        rows_in: 0_u64.into(),
        output: NodeTable::Absent,
    };
    let words = ryo_symbols::factory::new(Off);
    let owner = service_test::worker(words.clone(), Off);
    let policies = crate::builder::execution(Off, words);
    check(
        super::factory::new(
            &owner,
            policies.evaluator(),
            policies.resolver(),
            policies.native(),
            policies.order(),
            &mut first,
        ),
        super::factory::new(
            &owner,
            policies.evaluator(),
            policies.resolver(),
            policies.native(),
            policies.order(),
            &mut second,
        ),
    );
    let NodeTable::Materialized(TableHandle::Owned(rows)) = first.output else {
        panic!("the prepared worker must publish the selected rows")
    };
    assert_eq!(rows.rows_as_words(), [vec![3], vec![8]]);
    assert!(matches!(second.output, NodeTable::Absent));
}

fn check<'a, 'b, 'r, 's>(
    ready: impl KernelExecutionServicePort<'a, 'r>,
    missing: impl KernelExecutionServicePort<'b, 's>,
) {
    // Bind the same operation independently of either execution frame.
    let (shape, project, _) = service_test::unary();
    let plan = test_worker::restore(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &project,
        [PlanInput::Relation(0.into())],
        std::slice::from_ref(&shape),
        vec![TestTable::from_rows(&shape, &[&[9]])],
        Off,
    )
    .unwrap()
    .plan;
    let step = plan.as_ref().nodes[0].binding.as_ref().unwrap();
    assert_eq!(ready.execute(step), Ok(()));
    assert_eq!(missing.execute(step), Err(OperatorFault::NotRun));
}
