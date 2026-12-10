//! The `session_report` outbound port: consumes per-round execution tallies for reporting or
//! telemetry.

pub(crate) mod adapters;
pub mod constants;
pub mod factory;
pub mod interface;
pub mod types;

#[cfg(test)]
pub(crate) mod fixtures;
