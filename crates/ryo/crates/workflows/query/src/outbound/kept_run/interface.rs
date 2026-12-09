//! What the `kept_run` port asks for statically dispatched cross-run findings reuse.

use super::types::{KeptLookup, ScopeChange};
use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::types::KeptKey;

/// One call-local snapshot handle returned by [`KeptRunPort::lookup`].
pub trait KeptCall {
    /// Looks up a scope's whole-request record by its scope key.
    fn find(&self, key: &KeptKey) -> KeptLookup;

    /// Looks up a single file's record inside a previously kept scope.
    fn find_file(&self, scope: &KeptKey, file: &KeptKey) -> KeptLookup;
}

/// Statically dispatched session boundary for reading and publishing kept scopes.
pub trait KeptRunPort: Send + Sync {
    /// Call-local snapshot handle opened by [`Self::lookup`].
    type Call<'a>: KeptCall + 'a
    where
        Self: 'a;

    /// Opens one call-local snapshot at the start of a runnable batch.
    ///
    /// # Errors
    ///
    /// Returns [`CacheError`] when the backing store cannot be read or identified.
    fn lookup(&self) -> Result<Self::Call<'_>, CacheError>;

    /// Publishes changed scopes collected from `changed` before returning from the call.
    ///
    /// # Errors
    ///
    /// Returns [`CacheError`] when persisting the merged changes fails.
    fn keep<'a, F>(&'a self, call: Self::Call<'a>, changed: F) -> Result<(), CacheError>
    where
        F: FnMut(&mut Vec<ScopeChange>);
}
