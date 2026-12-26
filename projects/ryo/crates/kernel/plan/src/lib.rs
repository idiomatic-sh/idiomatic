#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

/// Construct the structural planner with caller-selected parser and instruments.
pub mod factory;
/// Vocabulary-bound structural pattern plans and static cost profiles (`EXPLAIN`).
pub mod pattern_plan;
