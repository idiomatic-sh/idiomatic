//! Verify kernel dispatch readiness checks reject unprepared worker buffers.
use super::service::check_step_ready;
use crate::compare::service::CompareService;
use crate::kernel_prepare::interface::KernelPrepareServicePort as _;
use crate::kernels::service::KernelsService;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorName;
use crate::test_tables::Store;
use crate::{FileBuffers, FunctionItems, OperatorCatalogService, OperatorItems, test_operations};
use instrumentation::Off;

#[test]
fn check_step_ready_rejects_unprepared_worker_shape() {
    let mut work = test_operations::workload(OperatorName::Rows, 1, Off).expect("rows workload");
    let kernels = KernelsService::new(
        &OperatorCatalogService::new(OperatorItems::all(), Off),
        CompareService::new(FunctionItems::all(), Off),
        ryo_symbols::factory::new(Off),
        Off,
        crate::kernels::concepts::select::factory::new(Off),
        crate::kernels::concepts::select_uniqueness::factory::new(Off),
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
    let buffers = FileBuffers::from(Store::<false>::default());
    assert_eq!(
        check_step_ready(&work.plan, &buffers, work.node, &prepared_step).err(),
        Some(OperatorFault::NotRun)
    );
}
