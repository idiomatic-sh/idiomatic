//! Builds the `judge` port adapters by constructor injection.

use super::adapters::plan::adapter::JudgePlanAdapter;
use crate::outbound::judge::interface::JudgePort;
use instrumentation::Instruments;
use ryo_plan::LowerServicePort;

/// Wraps the plan's lower service as the `judge` port; the edge calls it once.
#[must_use = "Pass the judge port into ValidateUseCaseImpl::new."]
pub fn plan<L, I>(lower: L, kit: I) -> impl JudgePort
where
    L: LowerServicePort + 'static,
    I: Instruments,
{
    JudgePlanAdapter::new(lower, kit)
}
