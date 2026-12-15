//! Shared contract suite and in-memory fake for the `load` port.

pub(crate) mod contract;
pub(crate) mod fake;
#[path = "../../../tests/support/load/fixtures.rs"]
pub(crate) mod queries;

/// Standard codecs for adapter tests.
pub(crate) mod snapshots;
