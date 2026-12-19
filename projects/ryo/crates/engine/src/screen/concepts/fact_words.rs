//! Per-file distinct fact-word caching for `ScreenNeed::FactColumnMatches`.

pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
mod types;
