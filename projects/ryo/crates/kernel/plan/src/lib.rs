#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

/// Parameter binding, Stage-1 summary extraction, Stage-2 comparison plans, and query validation.
pub mod compare_plan;
/// Construct the structural planner with caller-selected parser, lowerer, and instruments.
pub mod factory;
/// Top-level structural pattern lowering contract and shared lowering vocabulary types.
pub mod pattern_lower;
/// Vocabulary-bound structural pattern plans.
pub mod pattern_plan;
/// Typed 5-concept structural query builder lowering directly to canonical plans.
pub mod query_builder;
