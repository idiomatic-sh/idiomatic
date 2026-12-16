//! Demand-driven early empty decisions.
use crate::file_resources::interface::FileResourcesServicePort;
use crate::frame_owner::types::FrameLoan;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prefix::interface::PrefixServicePort;
use crate::run::types::FileBuffers;
use crate::stop_file::interface::StopFileServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// Select the syntax matcher and decision policy for this worker.
pub trait StopsServicePort<S: WorkerTablesServicePort>: Send + Sync {
    /// Scalar vocabulary selected for this worker.
    type Selection;
    /// Syntax worker shared by active scans and lazy probes.
    type Prefix: PrefixServicePort;
    /// Configuration borrowed by each file loan.
    type Decision;
    /// Loan selected at worker assembly for this prefix and storage backend.
    type File<'a, P, R>: StopFileServicePort<Selection = Self::Selection>
        + From<(
            &'a Self::Decision,
            &'a Self::Prefix,
            FrameLoan<&'a mut FileBuffers<S>>,
            &'a P,
            &'a mut R,
        )> + 'a
    where
        Self: 'a,
        S: 'a,
        P: PlanInputsServicePort<S> + 'a,
        R: FileResourcesServicePort + 'a;
    /// Borrow the configured syntax worker.
    fn prefix(&self) -> &Self::Prefix;
    /// Borrow the configured decision policy.
    fn decision(&self) -> &Self::Decision;
}
