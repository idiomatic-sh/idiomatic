//! Typed preparation and in-place execution of relational operations.
use crate::kernel_prepare::interface::KernelPrepareServicePort;
use crate::kernels::types::{KernelRun, PreparedStep};
use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::resources::interface::Resources;
use crate::run::concepts::run_driver::interface::RunDriverServicePort;
use crate::run::interface::PlanInputs;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// Runs a bound operation against the worker’s store.
pub trait KernelsServicePort<S: WorkerTablesServicePort>: KernelPrepareServicePort {
    /// Pull the producers required by this operation and publish its result.
    ///
    /// # Errors
    /// Returns the first fault from an upstream read or the selected operation.
    fn kernel<D, P, R>(
        &self,
        step: &PreparedStep,
        run: &mut KernelRun<'_, D, S, P, R>,
    ) -> Result<(), OperatorFault>
    where
        D: RunDriverServicePort<S>,
        P: PlanInputs<S>,
        R: Resources;
}
