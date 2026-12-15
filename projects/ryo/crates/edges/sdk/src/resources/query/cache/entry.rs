//! Dispatch findings operations to the store bound at construction.

use super::connections::CacheOpenerServicePort;
use super::interface::CacheEntryServicePort;
use super::types::CachePoint;
use instrumentation::Instruments as _;
use ryo_query::outbound::cache::errors::CacheError;
use ryo_query::outbound::cache::interface::CacheOutboundPort;
use ryo_query::outbound::cache::types::{CachePersistence, Kept};

/// Store selected at construction.
pub(super) struct CacheEntryService<C> {
    /// Findings adapter shared by all queries using this entry.
    store: C,
}

impl CacheEntryService<()> {
    /// Open the selected store exactly once. The memory clock covers the actual
    /// adapter allocation and binding before the first query can access it.
    pub(super) fn new(
        opener: impl CacheOpenerServicePort,
    ) -> CacheEntryService<impl CacheOutboundPort> {
        let meter = opener.memory_meter();
        let bind = || CacheEntryService {
            store: opener.open(),
        };
        match meter {
            Some(kit) => kit.measure(CachePoint::Memory.into(), bind),
            None => bind(),
        }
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
