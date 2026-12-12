//! Constants and cache bounds for the in-memory corpus adapter.

/// Maximum number of unknown entry observations retained in [`super::types::UnknownObservations`].
pub(super) const UNKNOWN_OBSERVATIONS: usize = 1_048_576_usize;

/// Canonical separator used for prefix matching in in-memory paths.
pub(super) const CANONICAL_SEPARATOR: char = '/';

/// Canonical separator string used when normalizing platform paths.
pub(super) const CANONICAL_SEPARATOR_STR: &str = "/";
