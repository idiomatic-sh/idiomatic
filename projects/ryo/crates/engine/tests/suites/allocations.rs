//! Native allocation suite module registration.

#[path = "answers/allocations_suite.rs"]
mod answers;
#[path = "completeness/allocations_suite.rs"]
mod completeness;
#[path = "cross_file/allocations_suite.rs"]
mod cross_file;
#[path = "demand/allocations_suite.rs"]
mod demand;
#[path = "direct_walk/allocations_suite.rs"]
mod direct_walk;
#[path = "file_lend/allocations_suite.rs"]
mod file_lend;
#[path = "file_visit/allocations_suite.rs"]
mod file_visit;
#[path = "rule_budget/allocations_suite.rs"]
mod rule_budget;
#[path = "scan/allocations_suite.rs"]
mod scan;
#[path = "screen/allocations_suite.rs"]
mod screen;
#[path = "shard_spread/allocations_suite.rs"]
mod shard_spread;
