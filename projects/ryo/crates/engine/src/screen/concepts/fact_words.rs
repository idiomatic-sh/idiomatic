//! Per-file distinct fact-word caching for `ScreenNeed::FactColumnMatches`.

pub(crate) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
