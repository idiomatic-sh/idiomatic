//! Native contract suite module registration.

#[path = "answers/contracts_suite.rs"]
mod answers;
#[path = "completeness/contracts_suite.rs"]
mod completeness;
#[path = "cross_file/contracts_suite.rs"]
mod cross_file;
#[path = "demand/contracts_suite.rs"]
mod demand;
#[path = "file_lend/contracts_suite.rs"]
mod file_lend;
#[path = "file_visit/contracts_suite.rs"]
mod file_visit;
#[path = "rule_budget/contracts_suite.rs"]
mod rule_budget;
#[path = "scan/contracts_suite.rs"]
mod scan;
#[path = "screen/contracts_suite.rs"]
mod screen;
#[path = "shard_spread/contracts_suite.rs"]
mod shard_spread;

#[path = "pack_compile/contract.rs"]
mod pack_compile;

#[path = "anchor_match/contract.rs"]
mod anchor_match;

#[path = "shared_flow/contract.rs"]
mod shared_flow;

#[path = "tree_cursor/contracts_suite.rs"]
mod tree_cursor;
