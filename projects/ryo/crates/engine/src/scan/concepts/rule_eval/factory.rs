//! Bind the file provider and operator buffers for one node execution.

use super::interface::RuleEvalServicePort;
use super::service::{NodeExecutionService, RuleEvalService};
use super::types::{LentFile, NodeEvalContext};
use crate::scan::concepts::answers::types::AnswerPlace;
use crate::scan::concepts::fact_access::interface::FactAccess;
use crate::scan::concepts::file_visit::types::GroupWorkerState;
use crate::scan::types::FileBytes;
use instrumentation::Instruments;
use ryo_operators::{OperatorCatalog, Run};
use ryo_table::{ByteSpan, Tables};

/// Reborrow the worker only until the selected node has been consumed.
pub(crate) fn new<'a, Runner, Op, S, F, Loc, I>(
    eval: &'a RuleEvalService<Runner, Op, I>,
    ctx: &'a NodeEvalContext<'a, S, I>,
    worker_group: &'a mut GroupWorkerState<S, I>,
    lent: &'a mut Option<LentFile<'_, F, I>>,
    locate: &'a mut Loc,
) -> impl RuleEvalServicePort<S>
where
    S: Tables,
    Runner: Run<S>,
    Op: OperatorCatalog,
    F: FactAccess<I>,
    Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace,
    I: Instruments,
{
    NodeExecutionService {
        eval,
        ctx,
        worker_group,
        lent,
        locate,
    }
}
