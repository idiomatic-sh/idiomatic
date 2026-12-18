//! Select the rule evaluator, publication policy, crossing origins, and recorder together.
use super::interface::RuleDispatchServicePort;
use super::service::RuleDispatchService;
use crate::scan::concepts::crossing_origins::interface::CrossingOriginsServicePort;
use crate::scan::concepts::outcomes::interface::OutcomesServicePort;
use crate::scan::concepts::rule_eval::interface::RuleEvalServicePort;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Bind one policy for all of a worker's rule turns.
pub fn new<S, I>(
    nodes: impl RuleEvalServicePort<S, I>,
    frontiers: impl OutcomesServicePort,
    origins: impl CrossingOriginsServicePort,
    instruments: I,
) -> impl RuleDispatchServicePort<S>
where
    S: Tables,
    I: Instruments,
{
    RuleDispatchService::new(nodes, frontiers, origins, instruments)
}
