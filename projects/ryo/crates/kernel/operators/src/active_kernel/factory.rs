//! Select an active execution of the configured worker.
use super::interface::ActiveKernelServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::interface::KernelsServicePort;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::run_driver::interface::RunDriverServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Open a single execution with the selected kernel's binding policy.
///
/// A second activation cannot reuse either mutable file port while the first is live.
///
/// ```compile_fail,E0499
/// # use ryo_operators::{active_kernel::factory, file_resources::interface::FileResourcesServicePort,
/// #    kernels::interface::KernelsServicePort, plan_inputs::interface::PlanInputsServicePort,
/// #    run_driver::interface::RunDriverServicePort};
/// # use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// # fn activate<S, K, D, P, R>(worker: &K, driver: &D, inputs: &mut P, resources: &mut R)
/// # where S: WorkerTablesServicePort, K: KernelsServicePort<S>, D: RunDriverServicePort<S>,
/// #    P: PlanInputsServicePort<S>, R: FileResourcesServicePort {
/// let first = factory::new(worker, driver, inputs, resources);
/// let second = factory::new(worker, driver, inputs, resources);
/// drop((first, second));
/// # }
/// ```
pub fn new<'a, S, K, D, P, R>(
    kernels: &'a K,
    driver: &'a D,
    inputs: &'a mut P,
    resources: &'a mut R,
) -> impl ActiveKernelServicePort<'a, S> + 'a
where
    S: Tables + 'a,
    K: KernelsServicePort<S>,
    D: RunDriverServicePort<S>,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
{
    K::Active::from((kernels, driver, inputs, resources))
}
