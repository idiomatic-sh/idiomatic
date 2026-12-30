//! Bind the selected structural parser, compare lowerer, and instrumentation into the multi-stage planner.

use super::concepts::compare_lowerer::interface::CompareLowererServicePort;
use super::interface::ComparePlanServicePort;
use super::service::ComparePlanService;
use instrumentation::Instruments;
use ryo_ryoql::pattern::interface::PatternServicePort;

/// Construct the parameterized and multi-stage RyoQL planner.
#[must_use = "use the compare planner to lower parameterized and multi-stage queries"]
pub fn new(
    parser: impl PatternServicePort,
    lowerer: impl CompareLowererServicePort,
    instruments: impl Instruments,
) -> impl ComparePlanServicePort {
    ComparePlanService::new(parser, lowerer, instruments)
}
