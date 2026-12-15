//! Demand-driven early empty decisions.
/// Checks whether a node is already known empty in the current file.
pub trait Stops<S: ryo_table::worker_tables::interface::WorkerTablesServicePort>:
    Send + Sync
{
    /// Borrow the configured syntax worker shared by active scans and lazy probes.
    type Prefix: crate::prefix::interface::PrefixServicePort;
    /// Borrow the configured syntax worker.
    fn prefix(&self) -> &Self::Prefix;
    /// Decide whether execution can stop before making any producer.
    fn stopped<P, R>(
        &self,
        program: &crate::prepare::types::PreparedProgram,
        node: crate::steps::types::PlanNodeId,
        buffers: &mut crate::run::types::FileBuffers<S>,
        inputs: &mut P,
        resources: &mut R,
    ) -> crate::stops::types::StopAnswer
    where
        P: crate::run::interface::PlanInputs<S>,
        R: crate::run::concepts::resources::interface::Resources;
}
