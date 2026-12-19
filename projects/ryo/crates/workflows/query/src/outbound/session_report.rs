//! The `session_report` outbound port: consumes per-round execution tallies for reporting or
//! telemetry.

pub(crate) mod adapters;
pub(crate) mod constants;
pub(crate) mod interface;
pub(crate) mod types;

#[cfg(test)]
pub(crate) mod fixtures;
