//! Typed preparation and in-place execution of relational operations.
pub use crate::kernels::concepts::binding::interface::KernelPrepare;
/// Runs a bound operation against the worker’s store.
pub trait Kernels<S: ryo_table::worker_tables::interface::WorkerTablesServicePort>:
    KernelPrepare
{
    /// Pull the producers required by this operation and publish its result.
    ///
    /// # Errors
    /// Returns the first fault from an upstream read or the selected operation.
    fn kernel<N, T, M, P, R>(
        &self,
        step: &crate::kernels::types::PreparedStep,
        run: &mut crate::kernels::types::KernelRun<
            '_,
            crate::run::service::RunService<N, T, M>,
            S,
            P,
            R,
        >,
    ) -> Result<(), crate::operator_catalog::errors::OperatorFault>
    where
        N: Kernels<S>,
        T: crate::stops::interface::Stops<S>,
        M: instrumentation::Instruments,
        P: crate::run::interface::PlanInputs<S>,
        R: crate::run::concepts::resources::interface::Resources<Instruments = P::Instruments>;
}
