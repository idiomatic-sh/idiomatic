#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

/// Stage-1 summary extraction, Stage-2 comparison plans, and admissibility validation.
pub mod compare_plan;
/// Construct the canonical typed Query Builder with caller-selected core and instruments.
pub mod factory;
/// Top-level structural pattern finalization and scan-bounds validation contract.
pub mod pattern_lower;
/// Vocabulary-bound structural pattern plans.
pub mod pattern_plan;
/// Typed 5-concept structural query builder lowering directly to canonical plans.
pub mod query_builder;
/// Arena lowering service translating fluent selector trees into canonical Stage-1 and Stage-2 plans.
pub mod select;
