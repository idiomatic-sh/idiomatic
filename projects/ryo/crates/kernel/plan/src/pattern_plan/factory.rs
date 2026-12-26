//! Bind the selected grammar to the planner.
use super::interface::PatternPlanServicePort;
use super::service::PatternPlanService;
use instrumentation::Instruments;
use ryo_ryoql::pattern::interface::PatternServicePort;

/// Construct the structural planner.
pub(crate) fn new(
    parser: impl PatternServicePort,
    instruments: impl Instruments,
) -> impl PatternPlanServicePort {
    PatternPlanService::new(parser, instruments)
}
