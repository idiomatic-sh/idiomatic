//! Stable point and path constants of the SDK cache selectors.

/// Construct the in-process cache selected by the caller.
pub(super) const MEMORY: &[u8] = b"sdk.cache.memory";

/// Canonical leading dot written into root-relative walk-skip entries.
pub(super) const SKIP_DOT: char = '.';

/// Canonical path separator written into root-relative walk-skip entries.
pub(super) const SKIP_SEPARATOR: char = '/';
