//! The `fact_extraction` concept: extracts per-file module notes from a parsed syntax tree.

pub(crate) mod constants;
pub(crate) mod factory;
pub(crate) mod interface;
mod service;

#[cfg(test)]
mod service_test;
