//! Builds the `judge` port adapters by constructor injection.

use crate::outbound::judge::interface::JudgeOutboundPort;
use instrumentation::Instruments;
use ryo_plan::lower::interface::Lower;

/// Wraps the plan's lower service as the `judge` port; the edge calls it once.
#[must_use = "Pass the judge port into the validation factory."]
pub fn plan<L, I>(lower: L, kit: I) -> impl JudgeOutboundPort
where
    L: Lower + 'static,
    I: Instruments,
{
    super::adapters::plan::factory::new(lower, kit)
}
