//! Bind node execution dependencies once, before the first file visit.
use super::interface::{NodeWorkerServicePort, RuleEvalServicePort};
use super::service::{NodeExecutionService, RuleEvalService};
use super::types::{LentFile, NodeEvalContext};
use crate::completeness::types::CompletenessParts;
use crate::scan::concepts::fact_access::interface::FactAccess;
use crate::scan::concepts::file_visit::types::GroupWorkerState;
use instrumentation::Instruments;
use ryo_operators::OperatorCatalog;
use ryo_operators::Run;
use ryo_operators::completeness::interface::CompletenessServicePort;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::table::interface::TableServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;

/// Select the node factory and retain the policy and operator collaborators.
pub(crate) fn new<S, Runner, Policy, Op, I, D, Tab, Lookup>(
    completeness: CompletenessParts<Runner, Policy, Op>,
    dictionaries: D,
    table: Tab,
    lookup: Lookup,
    instruments: I,
) -> impl RuleEvalServicePort<S, I> + Send + Sync
where
    S: Tables,
    Runner: Run<S> + Send + Sync,
    Policy: CompletenessServicePort + Send + Sync,
    Op: OperatorCatalog + Send + Sync,
    I: Instruments,
    D: InternServicePort<Instruments = I>,
    Tab: TableServicePort,
    Lookup: TreeLookupServicePort,
{
    RuleEvalService::new(completeness, dictionaries, table, lookup, instruments)
}

impl<
    'a,
    'f,
    Runner,
    Policy,
    Op,
    S: Tables,
    F: FactAccess,
    Loc,
    I,
    D: InternServicePort<Instruments = I>,
    Tab: TableServicePort,
    Lookup: TreeLookupServicePort,
>
    NodeWorkerServicePort<
        'a,
        'f,
        RuleEvalService<Runner, Policy, Op, I, D, Tab, Lookup>,
        S,
        F,
        Loc,
        I,
    > for NodeExecutionService<'a, 'f, Runner, Policy, Op, S, F, Loc, I, D, Tab, Lookup>
{
    fn new(
        factory: &'a RuleEvalService<Runner, Policy, Op, I, D, Tab, Lookup>,
        ctx: &'a NodeEvalContext<'a, S>,
        worker_group: &'a mut GroupWorkerState<S>,
        lent: &'a mut Option<LentFile<'f, F>>,
        locate: &'a mut Loc,
    ) -> Self {
        Self {
            eval: factory,
            ctx,
            worker_group,
            lent,
            locate,
        }
    }
}
