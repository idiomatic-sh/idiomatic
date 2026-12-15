//! Dispatch findings operations to the store bound at construction.

use super::interface::CacheEntryServicePort;
use ryo_query::outbound::cache::errors::CacheError;
use ryo_query::outbound::cache::interface::CacheOutboundPort;
use ryo_query::outbound::cache::types::{CachePersistence, Kept};

/// Store selected at construction.
pub(super) struct CacheEntryService<C> {
    /// Findings adapter shared by all queries using this entry.
    store: C,
}

impl<C: CacheOutboundPort> CacheEntryService<C> {
    /// Bind the adapter for the lifetime of the store.
    pub(super) const fn new(store: C) -> Self {
        Self { store }
    }
}

impl<C: CacheOutboundPort> CacheEntryServicePort for CacheEntryService<C> {
    fn persistence(&self) -> CachePersistence {
        self.store.persistence()
    }

    fn cache(&self) -> Result<Kept, CacheError> {
        self.store.read()
    }

    fn keep(&self, updates: &Kept) -> Result<(), CacheError> {
        self.store.keep(updates)
    }
}
