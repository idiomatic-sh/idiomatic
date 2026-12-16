//! Demand-driven early empty decisions.
use crate::prefix::interface::PrefixServicePort;
use crate::stop_file::interface::StopFileServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// Select the syntax matcher and decision policy for this worker.
pub trait StopsServicePort<S: WorkerTablesServicePort>: Send + Sync {
    /// Scalar vocabulary selected for this worker.
    type Selection;
    /// Syntax worker shared by active scans and lazy probes.
    type Prefix: PrefixServicePort;
    /// Policy that can borrow the live frame.
    type Decision: StopFileServicePort<Selection = Self::Selection>;
    /// Borrow the configured syntax worker.
    fn prefix(&self) -> &Self::Prefix;
    /// Borrow the configured decision policy.
    fn decision(&self) -> &Self::Decision;
}
