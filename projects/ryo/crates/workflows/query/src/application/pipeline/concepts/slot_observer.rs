//! Narrow per-slot project and source observer bound only to corpus and answer-codec ports.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
