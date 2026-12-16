//! Verify kernel dispatch readiness checks reject unprepared worker buffers.
use super::interface::ExecuteServicePort as _;
use crate::kernel_prepare::interface::KernelPrepareServicePort as _;
use crate::kernels::concepts::execution_binding::interface::ExecutionBindingServicePort as _;
use crate::kernels::service::KernelsService;
use crate::kernels::types::Evaluation;
use crate::kernels::types::SelectionPolicies;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorName;
use crate::run::interface::RunServicePort as _;
use crate::run::types::NodeTable;
use crate::test_tables::Store;
use crate::{
    compare::types::FunctionItems, operator_catalog::types::OperatorItems, run::types::FileBuffers,
    test_operations,
};
use instrumentation::Off;
use std::cell::OnceCell;

#[test]
fn check_step_ready_rejects_unprepared_worker_shape() {
    let mut work = test_operations::workload(OperatorName::Rows, 1, Off).expect("rows workload");
    let kernel_words = ryo_symbols::factory::new(Off);
    let kernels = KernelsService::new(
        &crate::operator_catalog::factory::new(OperatorItems, Off),
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off),
        crate::compare::concepts::binding::factory::new(Off, kernel_words.clone()),
        Off,
        SelectionPolicies {
            planner: crate::operator_catalog::concepts::select_execution::factory::new(Off),
            access: crate::kernels::concepts::select::factory::new(Off),
        },
        crate::kernels::concepts::select_uniqueness::factory::new(Off),
        crate::builder::execution(Off, kernel_words),
    );
    let prepared_step = kernels
        .prepare(
            &work.plan,
            work.node,
            &[],
            &[],
            &mut work.context.dictionary,
        )
        .expect("prepare kernel step");
    let mut buffers = FileBuffers::from(Store::<false>::default());
    let (driver, _) = work.worker.split_frame();
    let mut frame = Evaluation {
        driver,
        program: &work.plan,
        node: work.node,
        buffers: &mut buffers,
        inputs: &mut work.input,
        resources: &mut work.context,
        excluded: None,
        frame_slots: &[const { OnceCell::new() }; 2],
        primary_reader: None,
        rows_in: 0_u64.into(),
        output: NodeTable::Absent,
    };
    assert_eq!(
        kernels
            .execution(&mut frame)
            .check_step_ready(&prepared_step)
            .err(),
        Some(OperatorFault::NotRun)
    );
}
