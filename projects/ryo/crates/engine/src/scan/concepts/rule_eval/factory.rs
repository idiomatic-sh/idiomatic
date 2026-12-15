//! Bind node execution dependencies once, before the first file visit.
use super::interface::{NodeFactoryServicePort, NodeWorkerServicePort};
use super::service::{NodeExecutionService, RuleEvalService};
use super::types::{LentFile, NodeEvalContext};
use crate::completeness::types::CompletenessParts;
use crate::scan::concepts::answers::types::AnswerPlace;
use crate::scan::concepts::fact_access::interface::FactAccess;
use crate::scan::concepts::file_visit::types::GroupWorkerState;
use crate::scan::types::FileBytes;
use instrumentation::Instruments;
use ryo_operators::OperatorCatalog;
use ryo_operators::Run;
use ryo_operators::completeness::interface::CompletenessServicePort;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{TextBytes, TextLookup};
use ryo_table::table::interface::TableServicePort;
use ryo_table::table::types::{ByteSpan, Position};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;
use ryo_tree::tree_read::types::FileColumns;

/// Select the node factory and retain the policy and operator collaborators.
pub(crate) fn new<S, Runner, Policy, Op, I, D, Tab, Lookup>(
    completeness: CompletenessParts<Runner, Policy, Op>,
    dictionaries: D,
    table: Tab,
    lookup: Lookup,
    instruments: I,
) -> impl NodeFactoryServicePort<S, I> + Send + Sync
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
    Runner,
    Policy,
    Op,
    S,
    I,
    D: InternServicePort<Instruments = I>,
    Tab: TableServicePort,
    Lookup: TreeLookupServicePort,
> NodeFactoryServicePort<S, I> for RuleEvalService<Runner, Policy, Op, I, D, Tab, Lookup>
where
    S: Tables,
    Runner: Run<S>,
    Policy: CompletenessServicePort,
    Op: OperatorCatalog,
    I: Instruments,
{
    type Prefix = <Runner as Run<S>>::Prefix;
    fn prefix(&self) -> &Self::Prefix {
        self.completeness.runner.prefix()
    }
    /// Resolve a crossing key in this worker's dictionary.
    fn find_word(&self, words: &Dictionary, key: TextBytes<'_>) -> TextLookup {
        self.catalog_words.relations.dictionaries.find(words, key)
    }
    /// Iterate direct and embedded children with this worker’s selected lookup.
    fn child_rows<'a>(
        &self,
        tree: &'a FileColumns,
        parent: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        self.catalog_words.lookup.child_rows(tree, parent)
    }
    type Worker<'a, 'f, F, Loc>
        = NodeExecutionService<'a, 'f, Runner, Policy, Op, S, F, Loc, I, D, Tab, Lookup>
    where
        Self: 'a,
        S: 'a,
        I: 'f,
        F: FactAccess + 'f,
        Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace + 'a,
        'f: 'a;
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
