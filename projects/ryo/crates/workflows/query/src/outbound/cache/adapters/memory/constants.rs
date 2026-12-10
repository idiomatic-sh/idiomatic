//! Cap constant aliasing [`crate::outbound::cache::constants::MAX_KEPT_SCOPES`] for the
//! bounded in-memory cache adapter.

/// Maximum number of retained scopes held by [`super::types::KeptScopes`].
pub(super) const KEPT_SCOPES: usize = crate::outbound::cache::constants::MAX_KEPT_SCOPES;
