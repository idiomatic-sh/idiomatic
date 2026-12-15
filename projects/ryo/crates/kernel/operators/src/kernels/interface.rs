//! Typed preparation and in-place execution of relational operations.
pub use crate::kernels::concepts::binding::interface::KernelPrepare;
use crate::kernels::types::{KernelRun, PreparedStep};
use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::resources::interface::Resources;
use crate::run::interface::PlanInputs;
use crate::run::service::RunService;
use crate::stops::interface::Stops;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// Runs a bound operation against the worker’s store.
pub trait Kernels<S: WorkerTablesServicePort>: KernelPrepare {
    /// Pull the producers required by this operation and publish its result.
    ///
    /// # Errors
    /// Returns the first fault from an upstream read or the selected operation.
    fn kernel<N, T, M, P, R>(
        &self,
        step: &PreparedStep,
        run: &mut KernelRun<'_, RunService<N, T, M>, S, P, R>,
    ) -> Result<(), OperatorFault>
    where
        N: Kernels<S>,
        T: Stops<S>,
        M: Instruments,
        P: PlanInputs<S>,
        R: Resources;
}
