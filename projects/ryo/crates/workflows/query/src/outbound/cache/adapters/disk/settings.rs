//! Configuration settings bound once into `CacheDiskAdapter`.

use crate::outbound::cache::types::{CacheLimits, CacheStorage};

/// Configuration settings selecting backing storage and retention limits for `CacheDiskAdapter`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CacheDiskSettings {
    /// Backing storage mode (`Disabled` or `Directory(PathBuf)`).
    pub(super) storage: CacheStorage,
    /// Enforced byte, entry, path, and per-file hit retention limits.
    pub(super) limits: CacheLimits,
}
