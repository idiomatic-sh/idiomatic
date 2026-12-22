#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

#[cfg(test)]
extern crate self as ryo_plan;

/// Primitive call-argument consumers for pack expansion.
pub mod arguments;
/// Parse capture bindings for source matching.
pub mod captures;
#[cfg(test)]
mod cases;
/// Resolve repeated names before lowering relation or constant arguments.
pub mod deduplication;
/// Expanded operator steps and reader adjacency inspected by passes and partition.
pub mod expansion;
/// Construct typing, lowering, merge and normalization services with caller-selected inputs.
pub mod factory;
/// Syntax kind vocabulary checking over lowered steps.
pub mod kind_check;
/// Lowering, logical program merging, and typed query judgment.
pub mod lower;
/// Typed operator call builders for relational, graph, and grouping operators.
pub mod operators;
/// Structured call-argument parsers for domain operator arguments.
pub mod parsers;
/// File-local and cross-file cut analysis.
pub mod partition;
/// Marking passes over expanded steps.
pub mod passes;
pub mod pattern_plan;
/// Check a prepared query in declaration order.
pub mod statement_typing;
/// Typed operator call builders for span, text, render, prefix, and subtree-class operators.
pub mod text_ops;
/// Typed validation run by `LowerServicePort::judge`.
pub mod typing;
/// Select statement sessions and their shared recorder for typed checking.
pub mod typing_sessions;

// The shared planner assembly is available to all unit tests in this crate.
#[cfg(test)]
mod cases_test;
