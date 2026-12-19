//! Stable measuring-point, outcome, and scaling constants for the `memory` port.

/// Measuring point covering `MemoryOutboundPort::budget`.
pub(crate) const POINT_MEMORY_BUDGET: &[u8] = b"memory.budget";

/// Measuring point covering `MemoryOutboundPort::resident_bytes`.
pub(crate) const POINT_MEMORY_RESIDENT_BYTES: &[u8] = b"memory.resident_bytes";

/// Outcome name when memory resolution succeeded.
pub(crate) const OUTCOME_OK: &[u8] = b"ok";

/// Outcome name when host memory could not be read.
pub(crate) const OUTCOME_UNREADABLE: &[u8] = b"unreadable";

/// Outcome name when the host reported zero available or total memory.
pub(crate) const OUTCOME_NONE_AVAILABLE: &[u8] = b"none_available";

/// Outcome name when the requested budget exceeded host memory.
pub(crate) const OUTCOME_MORE_THAN_AVAILABLE: &[u8] = b"more_than_available";

/// Full-scale basis-points denominator (`10_000` = 100.00%).
pub(crate) const BASIS_POINTS_FULL: u16 = 10_000_u16;
