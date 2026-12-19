//! Stable point, outcome, count, and path constants of the SDK cache selectors.

/// Construct the in-process cache selected by the caller.
pub(super) const MEMORY: &[u8] = b"sdk.cache.memory";

/// Measure reading from an SDK findings cache store.
pub(super) const POINT_READ: &[u8] = b"cache.read";

/// Measure writing to an SDK findings cache store.
pub(super) const POINT_KEEP: &[u8] = b"cache.keep";

/// Outcome when a cache read returned no scopes.
pub(super) const OUTCOME_EMPTY: &[u8] = b"empty";

/// Outcome when a cache read loaded retained scopes.
pub(super) const OUTCOME_LOADED: &[u8] = b"loaded";

/// Outcome when a cache write stored updated scopes.
pub(super) const OUTCOME_WRITTEN: &[u8] = b"written";

/// Outcome when a cache write made no change.
pub(super) const OUTCOME_UNCHANGED: &[u8] = b"unchanged";

/// Count label for retained scopes in a cache snapshot.
pub(super) const COUNT_SCOPES: &[u8] = b"scopes";

/// Maximum number of scopes retained by the in-process memory store.
pub(super) const MAX_KEPT_SCOPES: usize = 64_usize;

/// Canonical leading dot written into root-relative walk-skip entries.
pub(super) const SKIP_DOT: char = '.';

/// Canonical path separator written into root-relative walk-skip entries.
pub(super) const SKIP_SEPARATOR: char = '/';
