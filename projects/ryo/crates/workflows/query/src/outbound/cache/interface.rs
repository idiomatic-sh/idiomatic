//! What the `cache` port asks of a findings store.

use super::errors::CacheError;
use super::types::{CachePersistence, Kept};

/// Store of request-scoped findings kept between runs.
pub trait CachePort: Send + Sync {
    /// Reports whether this store retains findings or discards every write.
    fn persistence(&self) -> CachePersistence {
        CachePersistence::Active
    }

    /// Reads an owned snapshot; missing, damaged, or another build's store reads empty.
    ///
    /// # Errors
    ///
    /// Returns [`CacheError::Unreadable`] when the store directory cannot be accessed or
    /// [`CacheError::Unidentified`] when the binary build identity is unavailable.
    fn read(&self) -> Result<Kept, CacheError>;

    /// Merges updated scopes in order, retaining the most recent scopes up to the store cap.
    ///
    /// # Errors
    ///
    /// Returns [`CacheError::Unwritable`] when the store cannot be written, synced, or persisted,
    /// or [`CacheError::Unidentified`] when the binary build identity is unavailable.
    fn keep(&self, updates: &Kept) -> Result<(), CacheError>;
}
