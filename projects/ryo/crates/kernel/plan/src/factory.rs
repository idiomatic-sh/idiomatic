//! Bind the selected structural grammar and pattern lowerer to the planner.
use crate::pattern_lower::interface::PatternLowerServicePort;
use crate::pattern_plan::interface::PatternPlanServicePort;
use instrumentation::Instruments;
use ryo_ryoql::pattern::interface::PatternServicePort;

/// Construct the structural planner.
#[must_use = "Use the planner to lower structural RyoQL rules into MatchPlans."]
pub fn new(
    parser: impl PatternServicePort,
    lowerer: impl PatternLowerServicePort,
    instruments: impl Instruments,
) -> impl PatternPlanServicePort {
    crate::pattern_plan::factory::new(parser, lowerer, instruments)
}
