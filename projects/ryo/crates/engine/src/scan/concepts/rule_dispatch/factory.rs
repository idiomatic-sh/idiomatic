//! Bind the active file and worker for the lifetime of a resolved rule.

use super::interface::RuleDispatchServicePort;
use super::service::{FileRuleService, RuleDispatchService};
use super::types::{RuleDispatchState, RuleLoopContext};
use crate::answers::types::AnswerPlace;
use crate::scan::concepts::rule_eval::interface::NodeFactoryServicePort;
use crate::scan::concepts::rule_eval::types::LentFile;
use crate::scan::types::FileBytes;
use instrumentation::Instruments;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;
use ryo_operators::run::interface::RunServicePort;
use ryo_table::{
    table::types::ByteSpan, worker_tables::interface::WorkerTablesServicePort as Tables,
};

/// Bind a single rule without resolving table views until screening requires them.
pub(crate) fn new<'a, Nodes, S, H, F, Loc, I, Exec: RunServicePort<S>>(
    dispatch: &'a RuleDispatchService<Nodes, I>,
    loop_ctx: &'a RuleLoopContext<'_, S>,
    lent: &'a mut Option<LentFile<'_, F>>,
    state: &'a mut RuleDispatchState<'_, '_, S, H, Exec>,
    locate: &'a mut Loc,
) -> impl RuleDispatchServicePort
where
    S: Tables,
    Nodes: NodeFactoryServicePort<S, I>,
    F: FactAccess,
    Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace,
    I: Instruments,
{
    FileRuleService {
        dispatch,
        loop_ctx,
        lent,
        state,
        locate,
    }
}
