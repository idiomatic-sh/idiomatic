//! Program replay suites.

/// Bind service replay and growth benchmarks.
pub(crate) mod bind;
/// Load service replay and growth benchmarks.
pub(crate) mod load;

/// Restore and verify portable program graphs.
pub(crate) mod program_snapshot;
/// Construction of one caller-selected loader.
pub(crate) mod selection;
