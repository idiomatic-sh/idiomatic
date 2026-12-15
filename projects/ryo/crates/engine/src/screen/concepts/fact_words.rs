//! Per-file distinct fact-word caching for `ScreenNeed::FactColumnMatches`.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
