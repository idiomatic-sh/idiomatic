//! Bind the complete caller-selected plan graph.
use super::service::LowerService;
use crate::expansion::interface::ExpansionServicePort;
use crate::kind_check::interface::KindCheckServicePort;
use crate::lower::concepts::judge::interface::JudgeServicePort;
use crate::lower::concepts::merge::interface::MergeServicePort;
use crate::lower::concepts::split::interface::SplitServicePort;
use crate::lower::concepts::step_intern::interface::StepInternServicePort;
use crate::lower::interface::LowerServicePort;
use crate::lower::interface::LowerStages;
use crate::lower::types::LowerParts;
use crate::partition::concepts::pushdown::interface::PushdownServicePort;
use crate::partition::interface::PartitionServicePort;
use crate::passes::interface::PassesServicePort;
use crate::typing::interface::TypingServicePort;
use instrumentation::Instruments;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort;

/// Construct a planner without choosing any collaborators.
pub fn new<S, X, K, T, P, R, I, F, H, J, A, L>(
    instruments: I,
    parts: LowerParts<S, X, K, T, P, R>,
    stages: LowerStages<F, H, J, A, L>,
) -> impl LowerServicePort
where
    S: MergeServicePort + Send + Sync,
    X: ExpansionServicePort,
    K: KindCheckServicePort,
    T: TypingServicePort,
    P: PassesServicePort,
    R: PartitionServicePort,
    I: Instruments,
    F: PushdownServicePort,
    H: SplitServicePort + Send + Sync,
    J: JudgeServicePort + Send + Sync,
    A: StepInternServicePort + Send + Sync,
    L: LogicalProgramServicePort + Send + Sync,
{
    LowerService::new(instruments, parts, stages)
}
