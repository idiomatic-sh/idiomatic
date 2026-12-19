//! The typescript domain's `fact_notes` concept: per-file module specifier notes left for project analysis.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
