//! Select the per-file evaluation graph.
use super::interface::EvaluationServicePort;
use super::service::EvaluationService;
use crate::scan::concepts::rule_dispatch::interface::RuleDispatchServicePort;
use crate::scan::concepts::screening_pass::interface::ScreeningPassServicePort;
use crate::scan::concepts::upfront_fill::interface::UpfrontFillServicePort;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Use the caller's screening, dispatch, fill and recording policies.
pub fn new<S, I>(
    pass: impl ScreeningPassServicePort<I>,
    dispatch: impl RuleDispatchServicePort<S> + Send + Sync,
    upfront: impl UpfrontFillServicePort + Send + Sync,
    instruments: I,
) -> impl EvaluationServicePort<S, I>
where
    S: WorkerTablesServicePort,
    I: Instruments,
{
    EvaluationService::new(pass, dispatch, upfront, instruments)
}
