//! Allocation suites for top-level operator services.

#[path = "compare/allocations_suite.rs"]
pub(crate) mod compare;
#[path = "direct_match/allocations_suite.rs"]
pub(crate) mod direct_match;
#[path = "flat_tree_validator/allocations_suite.rs"]
pub(crate) mod flat_tree_validator;
#[path = "lexical_scope/allocations_suite.rs"]
pub(crate) mod lexical_scope;
#[path = "walk_runner/allocations_suite.rs"]
pub(crate) mod walk_runner;
