//! Select an active execution of the configured worker.
use super::interface::{ActiveKernelFactory, ActiveKernelServicePort};
use super::service::ActiveKernelService;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::execution_binding::interface::ExecutionBindingServicePort;
use crate::kernels::service::KernelsService;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::run_driver::interface::RunDriverServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Open a single execution with the selected kernel's binding policy.
pub fn new<'a, S, K, D, P, R>(
    kernels: &'a K,
    driver: &'a D,
    inputs: &'a mut P,
    resources: &'a mut R,
) -> impl ActiveKernelServicePort<'a, S> + 'a
where
    S: Tables + 'a,
    K: ActiveKernelFactory<S>,
    D: RunDriverServicePort<S>,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
{
    K::bind(kernels, driver, inputs, resources)
}

impl<Policies, S: Tables, C, I, Binder, Select, Uniqueness, Ops, Fns> ActiveKernelFactory<S>
    for KernelsService<C, I, Binder, Select, Uniqueness, Policies, Ops, Fns>
where
    Self: ExecutionBindingServicePort + ObservationServicePort,
{
    fn bind<'a, D, P, R>(
        kernels: &'a Self,
        driver: &'a D,
        inputs: &'a mut P,
        resources: &'a mut R,
    ) -> impl ActiveKernelServicePort<'a, S> + 'a
    where
        S: 'a,
        D: RunDriverServicePort<S>,
        P: PlanInputsServicePort<S>,
        R: FileResourcesServicePort,
    {
        ActiveKernelService::new(
            kernels.operation_observer(),
            kernels,
            driver,
            inputs,
            resources,
        )
    }
}
