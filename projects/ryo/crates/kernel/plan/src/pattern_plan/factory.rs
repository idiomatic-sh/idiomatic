//! Construct the canonical structural planner from a caller-selected query builder and instruments.

use super::interface::PatternPlanServicePort;
use super::service::PatternPlanService;
use crate::query_builder::interface::QueryBuilderServicePort;
use instrumentation::Instruments;

/// Construct the canonical structural planner.
pub(crate) fn new(
    builder: impl QueryBuilderServicePort,
    instruments: impl Instruments,
) -> impl PatternPlanServicePort {
    PatternPlanService::new(builder, instruments)
}
