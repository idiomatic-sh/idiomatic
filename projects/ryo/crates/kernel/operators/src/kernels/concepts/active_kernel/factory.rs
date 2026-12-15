//! Select an active execution of the configured worker.
use super::interface::{ActiveKernelFactory, ActiveKernelServicePort};
use super::service::ActiveKernelService;
use crate::kernels::concepts::execution_binding::interface::ExecutionBindingServicePort;
use crate::kernels::service::KernelsService;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::run::concepts::run_driver::interface::RunDriverServicePort;
use crate::run::interface::{PlanInputs, Resources};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

impl<S: Tables, C, I, Words, Select, Uniqueness, Ops, Fns> ActiveKernelFactory<S>
    for KernelsService<C, I, Words, Select, Uniqueness, Ops, Fns>
where
    Self: ExecutionBindingServicePort + ObservationServicePort,
{
    fn new<'a, D, P, R>(
        kernels: &'a Self,
        driver: &'a D,
        inputs: &'a mut P,
        resources: &'a mut R,
    ) -> impl ActiveKernelServicePort<'a, S> + 'a
    where
        S: 'a,
        D: RunDriverServicePort<S>,
        P: PlanInputs<S>,
        R: Resources,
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
