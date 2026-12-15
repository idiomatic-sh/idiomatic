//! Construct the component behind its contract.
use super::interface::EvaluationServicePort;
use super::service::EvaluationService;
use crate::scan::concepts::rule_eval::interface::RuleEvalServicePort;
use crate::scan::concepts::screening_pass::interface::ScreeningPassServicePort;
use instrumentation::Instruments;
use ryo_operators::prefix::interface::PrefixServicePort;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::table::interface::TableServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;

/// Retain the caller-selected screening pass and operator evaluator.
pub(crate) fn new<S, Pass, Nodes, Prefix, I, D, Tab, Lookup>(
    pass: Pass,
    nodes: Nodes,
    prefix: Prefix,
    dictionaries: D,
    table: Tab,
    lookup: Lookup,
    instruments: I,
) -> impl EvaluationServicePort<S, I>
where
    Pass: ScreeningPassServicePort<I>,
    Nodes: RuleEvalServicePort<S, I> + Send + Sync,
    Prefix: PrefixServicePort,
    S: Tables,
    I: Instruments,
    D: InternServicePort<Instruments = I>,
    Tab: TableServicePort,
    Lookup: TreeLookupServicePort,
{
    EvaluationService::new(
        pass,
        nodes,
        prefix,
        dictionaries,
        table,
        lookup,
        instruments,
    )
}
