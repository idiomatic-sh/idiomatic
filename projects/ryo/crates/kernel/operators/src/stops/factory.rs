//! Select the early-empty policy for one worker.
use super::interface::StopsServicePort;
use super::service::StopsService;
use crate::prefix::interface::PrefixServicePort;
use crate::stop_file::interface::StopFileServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Share the caller's prefix matcher with the selected decision policy.
///
/// ```compile_fail,E0603
/// use ryo_operators::stops::service::StopsService;
/// ```
pub fn new<S, D, Prefix>(
    decision: D,
    prefix: Prefix,
) -> impl StopsServicePort<S, Prefix = Prefix, Selection = D::Selection, Decision = D> + Clone
where
    S: WorkerTablesServicePort,
    D: StopFileServicePort + Clone,
    Prefix: PrefixServicePort,
{
    StopsService::new(decision, prefix)
}
