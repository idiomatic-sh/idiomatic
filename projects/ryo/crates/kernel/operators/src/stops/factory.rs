//! Select the early-empty policy for one worker.
use super::interface::StopsServicePort;
use super::service::StopsService;
use crate::compare::concepts::scalar_selection::interface::ScalarSelectionServicePort;
use crate::prefix::interface::PrefixServicePort;
use crate::stops::concepts::decision::interface::DecisionServicePort;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Share the caller's prefix matcher with the selected decision policy.
/// The selected scalar vocabulary must be usable by the worker's kernel binder.
///
/// ```compile_fail,E0603
/// use ryo_operators::stops::service::StopsService;
/// ```
pub fn new<I, S, D, Prefix>(
    decision: D,
    prefix: Prefix,
    instruments: &I,
) -> impl StopsServicePort<S, Prefix = Prefix, Selection = D::Selection, Decision = D::Policy>
+ Clone
+ use<I, S, D, Prefix>
where
    I: Instruments,
    S: WorkerTablesServicePort,
    D: DecisionServicePort + Clone,
    D::Selection: ScalarSelectionServicePort + Clone + Send + Sync,
    Prefix: PrefixServicePort,
{
    StopsService::new(decision, prefix, instruments)
}
