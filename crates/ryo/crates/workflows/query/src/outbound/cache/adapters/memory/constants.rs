//! Capacity bound for the in-memory `cache` adapter.

/// Maximum number of retained scopes held by [`super::types::KeptScopes`].
pub(super) const KEPT_SCOPES: usize = 8;
