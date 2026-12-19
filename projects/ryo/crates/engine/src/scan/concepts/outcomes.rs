//! Per-file answer outcomes, partial-read evidence, and scan/open counters.

pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
