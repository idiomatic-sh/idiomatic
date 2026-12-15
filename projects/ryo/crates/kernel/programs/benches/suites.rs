//! Program replay suites.

/// Bind service replay and growth benchmarks.
pub(crate) mod bind;
/// Load service replay and growth benchmarks.
pub(crate) mod load;

/// Construction of one caller-selected loader.
pub(crate) mod selection;
/// Restore and verify portable program graphs.
pub(crate) mod snapshot;
