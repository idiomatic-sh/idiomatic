//! Builds the `judge` port adapters by constructor injection.

use super::adapter::JudgePlanAdapter;
use crate::outbound::judge::interface::JudgeOutboundPort;
use instrumentation::Instruments;
use ryo_plan::lower::interface::LowerServicePort;

/// Wraps the plan's lower service as the `judge` port. The caller chooses the worker and recorder.
#[must_use = "Pass the judge port into the validation factory."]
pub(crate) fn new<L, I>(lower: L, kit: I) -> impl JudgeOutboundPort
where
    L: LowerServicePort,
    I: Instruments,
{
    JudgePlanAdapter::new(lower, kit)
}
