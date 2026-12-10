//! Bounded interior-mutable state owned by [`super::adapter::CacheMemoryAdapter`].

use crate::outbound::cache::types::KeptEntry;
use std::sync::Mutex;

/// Retained scopes guarded by a per-adapter mutex and bounded by [`super::constants::KEPT_SCOPES`].
#[derive(Debug, Default)]
pub(super) struct KeptScopes {
    /// Ordered retained scopes, least recent first.
    pub(super) inner: Mutex<Vec<KeptEntry>>,
}
