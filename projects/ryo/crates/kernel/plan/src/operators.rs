//! Typed operator call builders for relational, graph, and grouping operators.

mod constants;
pub(crate) mod factory;
/// Operations exposed to composition callers.
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
