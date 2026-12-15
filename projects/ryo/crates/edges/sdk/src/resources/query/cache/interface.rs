//! Findings operations exposed to the SDK's query cache handle.

use ryo_query::outbound::cache::errors::CacheError;
use ryo_query::outbound::cache::types::{CachePersistence, Kept};

/// Access the selected findings store across successive queries.
pub trait CacheEntryServicePort: Send + Sync {
    /// Whether a subsequent query can reuse the findings.
    fn persistence(&self) -> CachePersistence;

    /// Snapshot the findings available for reuse by the next query.
    ///
    /// # Errors
    ///
    /// Returns the store's failure when its identity or contents cannot be read.
    fn cache(&self) -> Result<Kept, CacheError>;

    /// Commit the findings for subsequent calls.
    ///
    /// # Errors
    ///
    /// Propagates failures from the selected store.
    fn keep(&self, updates: &Kept) -> Result<(), CacheError>;
}
