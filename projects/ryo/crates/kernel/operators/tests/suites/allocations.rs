//! Allocation suites for top-level operator services.

#[path = "compare/allocations_suite.rs"]
pub(crate) mod compare;
#[path = "direct_match/allocations_suite.rs"]
pub(crate) mod direct_match;
#[path = "walk_runner/allocations_suite.rs"]
pub(crate) mod walk_runner;
