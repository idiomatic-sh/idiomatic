//! Select the early-empty policy for one worker.
use super::interface::StopsServicePort;
use super::service::StopsService;
use crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use crate::compare::concepts::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::compare::concepts::scalar_selection::interface::ScalarSelectionServicePort;
use crate::prefix::interface::PrefixServicePort;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Bind the prefix matcher, scalar selection, glob compiler and recorder used for stop decisions.
///
/// The worker supplies the table store when it lends its active frame.
///
/// ```compile_fail,E0603
/// use ryo_operators::stops::service::StopsService;
/// ```
pub fn new<S, Fns, Prefix, I>(
    evaluation: impl EvaluationBindingServicePort
    + ScalarBindingsServicePort<Selection = Fns>
    + Clone
    + Send
    + Sync,
    prefix: Prefix,
    instruments: I,
) -> impl StopsServicePort<S, Prefix = Prefix, Selection = Fns> + Clone
where
    S: WorkerTablesServicePort,
    Fns: ScalarSelectionServicePort + Clone + Send + Sync,
    Prefix: PrefixServicePort,
    I: Instruments,
{
    StopsService::new(evaluation, prefix, instruments)
}
