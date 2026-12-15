//! Bind the file provider and operator buffers for one node execution.

use super::interface::{NodeFactoryServicePort, NodeWorkerServicePort, RuleEvalServicePort};
use super::service::{NodeExecutionService, RuleEvalService};
use super::types::{LentFile, NodeEvalContext};
use crate::scan::concepts::answers::types::AnswerPlace;
use crate::scan::concepts::fact_access::interface::FactAccess;
use crate::scan::concepts::file_visit::types::GroupWorkerState;
use crate::scan::types::FileBytes;
use instrumentation::Instruments;
use ryo_operators::{OperatorCatalog, Run};
use ryo_table::{table::types::ByteSpan, worker_tables::interface::WorkerTablesServicePort as Tables};

/// Reborrow the worker only until the selected node has been consumed.
pub(crate) fn new<'a, Nodes, S, F, Loc, I>(
    eval: &'a Nodes,
    ctx: &'a NodeEvalContext<'a, S, I>,
    worker_group: &'a mut GroupWorkerState<S>,
    lent: &'a mut Option<LentFile<'_, F, I>>,
    locate: &'a mut Loc,
) -> impl RuleEvalServicePort<S>
where
    S: Tables,
    Nodes: NodeFactoryServicePort<S, I>,
    F: FactAccess<I>,
    Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace,
    I: Instruments,
{
    Nodes::Worker::new(eval, ctx, worker_group, lent, locate)
}

impl<Runner, Op, S, I, D: ryo_symbols::intern::interface::InternServicePort<Instruments = I>>
    NodeFactoryServicePort<S, I> for RuleEvalService<Runner, Op, I, D>
where
    S: Tables,
    Runner: Run<S>,
    Op: OperatorCatalog,
    I: Instruments,
{
    /// Resolve a crossing key in this worker's dictionary.
    fn find_word(
        &self,
        words: &ryo_symbols::intern::types::Dictionary,
        key: ryo_symbols::lookup::types::TextBytes<'_>,
    ) -> ryo_symbols::lookup::types::TextLookup {
        self.catalog_words.relations.dictionaries.find(words, key)
    }
    type Worker<'a, 'f, F, Loc>
        = NodeExecutionService<'a, 'f, Runner, Op, S, F, Loc, I, D>
    where
        Self: 'a,
        S: 'a,
        I: 'f,
        F: FactAccess<I> + 'f,
        Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace + 'a,
        'f: 'a;
}

impl<
    'a,
    'f,
    Runner,
    Op,
    S: Tables,
    F: FactAccess<I>,
    Loc,
    I,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
> NodeWorkerServicePort<'a, 'f, RuleEvalService<Runner, Op, I, D>, S, F, Loc, I>
    for NodeExecutionService<'a, 'f, Runner, Op, S, F, Loc, I, D>
{
    fn new(
        factory: &'a RuleEvalService<Runner, Op, I, D>,
        ctx: &'a NodeEvalContext<'a, S, I>,
        worker_group: &'a mut GroupWorkerState<S>,
        lent: &'a mut Option<LentFile<'f, F, I>>,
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
