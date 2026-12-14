//! Bind the active file and worker for the lifetime of a resolved rule.

use super::interface::RuleDispatchServicePort;
use super::service::{ResolvedRuleService, RuleDispatchService};
use super::types::{RuleOutputs, RuleTarget};
use crate::scan::concepts::answers::types::AnswerPlace;
use crate::scan::concepts::fact_access::interface::FactAccess;
use crate::scan::concepts::file_visit::types::GroupWorkerState;
use crate::scan::concepts::rule_eval::types::LentFile;
use crate::scan::types::FileBytes;
use instrumentation::Instruments;
use ryo_operators::{OperatorCatalog, Run};
use ryo_table::{ByteSpan, Tables};

/// Bind a single rule without resolving table views until screening requires them.
pub(crate) fn new<'a, Runner, Op, S, F, P, O, Loc, I>(
    dispatch: &'a RuleDispatchService<Runner, Op, I>,
    target: &'a RuleTarget<'a, S, P, O, I>,
    lent: &'a mut Option<LentFile<'_, F, I>>,
    worker_group: &'a mut GroupWorkerState<S, I>,
    locate: &'a mut Loc,
    outputs: RuleOutputs<'a, S>,
) -> impl RuleDispatchServicePort<S>
where
    S: Tables,
    Runner: Run<S>,
    Op: OperatorCatalog,
    F: FactAccess<I>,
    Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace,
    I: Instruments,
{
    ResolvedRuleService {
        dispatch,
        target,
        lent,
        worker_group,
        locate,
        outputs,
    }
}
