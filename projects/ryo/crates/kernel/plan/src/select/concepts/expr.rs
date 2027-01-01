//! Internal sub-concept owning opaque fluent `Expr`, `WindowSeries`, `Cond`, `CondGroup`, `Flow`, and `FlowStep` builders.

/// Construct the profiled `ExprServicePort` implementation.
pub mod factory;
/// Internal expression conversion contract.
pub mod interface;
mod service;

#[cfg(test)]
mod service_test;
