//! Allocation suites for top-level operator services.

#[path = "direct_match/allocations_suite.rs"]
pub(crate) mod direct_match;
#[path = "direct_walk/allocations_suite.rs"]
pub(crate) mod direct_walk;
#[path = "walk_runner/allocations_suite.rs"]
pub(crate) mod walk_runner;
