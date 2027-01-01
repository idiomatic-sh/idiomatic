//! Construct the canonical structural planner from a caller-selected query builder and instruments.

use crate::pattern_plan::interface::PatternPlanServicePort;
use crate::query_builder::interface::QueryBuilderServicePort;
use instrumentation::Instruments;

/// Construct the canonical structural planner.
#[must_use = "use the planner to lower typed QuerySpec inputs into canonical MatchPlans"]
pub fn new(
    builder: impl QueryBuilderServicePort,
    instruments: impl Instruments,
) -> impl PatternPlanServicePort {
    crate::pattern_plan::factory::new(builder, instruments)
}
