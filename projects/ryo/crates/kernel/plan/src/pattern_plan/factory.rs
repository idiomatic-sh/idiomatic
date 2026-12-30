//! Bind the selected grammar and lowerer to the planner.

use super::interface::PatternPlanServicePort;
use super::service::PatternPlanService;
use crate::pattern_lower::interface::PatternLowerServicePort;
use instrumentation::Instruments;
use ryo_ryoql::pattern::interface::PatternServicePort;

/// Construct the structural planner.
pub(crate) fn new(
    parser: impl PatternServicePort,
    lowerer: impl PatternLowerServicePort,
    instruments: impl Instruments,
) -> impl PatternPlanServicePort {
    PatternPlanService::new(parser, lowerer, instruments)
}
