//! The `fact_extraction` concept: extracts per-file module notes from a parsed syntax tree.

pub(crate) mod constants;
pub(crate) mod interface;
pub(crate) mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
