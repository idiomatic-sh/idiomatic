#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub mod anchor_match;
pub mod answers;
/// Shared policy for incomplete operator inputs during file and project evaluation.
pub mod completeness;
/// Cross-file evaluation: handover transfer, project population joining, last-reader release,
/// repeat memoization, rule budgets, and shard spreading.
pub mod cross_file;
pub mod demand;
pub mod direct_match;
pub mod direct_walk;
pub mod factory;
pub mod file_lend;
pub mod file_visit;
pub mod host_tables;
pub mod missing;
pub mod pack_compile;
pub mod project_tables;
pub mod rule_budget;
/// Per-file scanning: call preparation, worker setup, screening pass, lazy fills, answers, and carry.
pub mod scan;
pub mod scan_family;
/// File screening: owner-side screen preparation and two-pass per-file screening.
pub mod screen;
pub mod shard_spread;
pub mod shared_flow;
pub mod source_read;
pub mod whole_file_openers;

#[cfg(test)]
extern crate self as ryo_engine;
