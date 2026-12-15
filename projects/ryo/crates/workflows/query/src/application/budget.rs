//! Resident-memory `RuleBudget` adapter bridging `MemoryOutboundPort` to `ryo_engine::RuleBudget`.

pub mod constants;
pub mod service;
pub mod types;

#[cfg(test)]
mod service_test;
