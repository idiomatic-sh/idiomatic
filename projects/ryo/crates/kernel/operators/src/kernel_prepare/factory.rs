//! Bind one replacement into the worker's kernel selection.
use super::service::KernelPrepareService;
use super::service::RoutedKernelService;
use crate::compare::collections::functions::interface::ScalarFamily;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::active_kernel::interface::{
    ActiveKernelFactory, ActiveKernelServicePort,
};
use crate::kernels::interface::KernelsServicePort;
use crate::operator_catalog::types::OperatorName;
use crate::run::concepts::run_driver::interface::RunDriverServicePort;
use crate::run::interface::PlanInputs;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Keep the same scalar vocabulary in both branches of the selected kernel set.
pub(crate) fn new<S, K, X>(
    primary: K,
    name: OperatorName,
    replacement: X,
    kit: impl Instruments,
) -> impl KernelsServicePort<S> + ScalarFamily<Selection = K::Selection>
where
    S: WorkerTablesServicePort,
    K: KernelsServicePort<S> + ScalarFamily,
    X: KernelsServicePort<S> + ScalarFamily<Selection = K::Selection>,
{
    KernelPrepareService {
        primary,
        name,
        replacement,
        kit,
    }
}

impl<S: WorkerTablesServicePort, K: KernelsServicePort<S>, X: KernelsServicePort<S>, I: Instruments>
    ActiveKernelFactory<S> for KernelPrepareService<K, X, I>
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
        P: PlanInputs<S>,
        R: FileResourcesServicePort,
    {
        RoutedKernelService::new(kernels, driver, inputs, resources)
    }
}
