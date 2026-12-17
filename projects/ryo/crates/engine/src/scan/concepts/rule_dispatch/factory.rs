//! Select the rule evaluator, publication policy and recorder together.
use super::interface::RuleDispatchServicePort;
use super::service::RuleDispatchService;
use crate::scan::concepts::outcomes::interface::OutcomesServicePort;
use crate::scan::concepts::rule_eval::interface::NodeFactoryServicePort;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Bind one policy for all of a worker's rule turns.
pub fn new<S: Tables, I: Instruments>(
    nodes: impl NodeFactoryServicePort<S, I>,
    frontiers: impl OutcomesServicePort,
    instruments: I,
) -> impl RuleDispatchServicePort<S> {
    RuleDispatchService::new(nodes, frontiers, instruments)
}
