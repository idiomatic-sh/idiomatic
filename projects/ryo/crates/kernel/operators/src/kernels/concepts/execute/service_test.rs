//! Verify kernel dispatch readiness checks reject unprepared worker buffers.
use super::service::check_step_ready;
use crate::compare::service::CompareService;
use crate::kernels::concepts::binding::interface::KernelPrepare as _;
use crate::kernels::service::KernelsService;
use crate::operator_catalog::concepts::name::types::OperatorName;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::interface::WorkerFactory;

use crate::test_operations::workload;
use crate::test_tables::Store;
use instrumentation::Off;

#[test]
fn check_step_ready_rejects_unprepared_worker_shape() {
    let mut work = workload(OperatorName::Rows, 1, Off).expect("rows workload");
    let kernels = KernelsService::new(
        &crate::OperatorCatalogService::new(crate::OperatorItems::all(), Off),
        CompareService::new(crate::FunctionItems::all(), Off),
        ryo_operators::SelectExecutionService::new(Off),
        Off,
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
    let buffers = WorkerFactory::open(
        &Store::<false>::default(),
        ryo_table::WorkerShare(1_usize.into()),
    );
    assert_eq!(
        check_step_ready(&work.plan, &buffers, work.node, &prepared_step).err(),
        Some(OperatorFault::NotRun)
    );
}
