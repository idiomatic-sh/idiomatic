//! Allocations for structural plan lowering and query building.
#[path = "pattern_lower/allocations_suite.rs"]
pub(crate) mod pattern_lower;
#[path = "pattern_plan/allocations_suite.rs"]
pub(crate) mod pattern_plan;
#[path = "query_builder/allocations_suite.rs"]
pub(crate) mod query_builder;
