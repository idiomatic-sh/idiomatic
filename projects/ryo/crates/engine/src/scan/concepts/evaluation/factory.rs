//! Select the per-file evaluation graph.
use super::interface::EvaluationServicePort;
use super::service::EvaluationService;
use crate::scan::concepts::rule_eval::interface::NodeFactoryServicePort;
use crate::scan::concepts::screening_pass::interface::ScreeningPassServicePort;
use crate::scan::concepts::upfront_fill::interface::UpfrontFillServicePort;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Use the caller's screening, node, fill and recording policies.
pub fn new<S: WorkerTablesServicePort, I: Instruments>(
    pass: impl ScreeningPassServicePort<I>,
    nodes: impl NodeFactoryServicePort<S, I> + Send + Sync,
    upfront: impl UpfrontFillServicePort + Send + Sync,
    instruments: I,
) -> impl EvaluationServicePort<S, I> {
    EvaluationService::new(pass, nodes, upfront, instruments)
}
