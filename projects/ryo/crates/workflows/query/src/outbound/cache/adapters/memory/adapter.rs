//! Bounded in-memory [`CacheOutboundPort`] adapter for in-process reuse.

use super::constants::KEPT_SCOPES;
use super::types::KeptScopes;
use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::interface::CacheOutboundPort;
use crate::outbound::cache::types::{
    BuildIdentityLookup, CacheCount, CacheOutcome, CachePersistence, CachePoint, Kept,
};
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, OutcomeName, PointName,
};
use std::sync::PoisonError;

/// In-process [`CacheOutboundPort`] adapter keeping at most `MAX_KEPT_SCOPES` scopes.
#[derive(Debug)]
pub(super) struct CacheMemoryAdapter<I> {
    /// Bounded retained scopes owned by this adapter instance.
    scopes: KeptScopes,
    /// Injected measurement kit.
    instruments: I,
}

impl<I> CacheMemoryAdapter<I> {
    /// Builds an empty in-memory cache adapter.
    #[must_use = "use the constructed memory cache adapter as a CacheOutboundPort"]
    pub(super) fn new(instruments: I) -> Self {
        Self {
            scopes: KeptScopes::default(),
            instruments,
        }
    }
}

impl<I: Instruments> CacheOutboundPort for CacheMemoryAdapter<I> {
    fn persistence(&self) -> CachePersistence {
        CachePersistence::Active
    }

    fn read(&self) -> Result<Kept, CacheError> {
        let point = PointName::from(CachePoint::Read);
        let start = self.instruments.enter(point);
        let snapshot = self
            .scopes
            .inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let outcome = if snapshot.is_empty() {
            CacheOutcome::Empty
        } else {
            CacheOutcome::Loaded
        };
        self.instruments.outcome(point, OutcomeName::from(outcome));
        let counts = [MeasurementCount {
            name: CountName::from(CacheCount::Scopes),
            value: CountAmount::from(u64::try_from(snapshot.len()).unwrap_or(u64::MAX)),
        }];
        self.instruments.leave(start, &counts);
        Ok(Kept { scopes: snapshot })
    }

    fn keep(&self, updates: &Kept) -> Result<(), CacheError> {
        let point = PointName::from(CachePoint::Keep);
        let start = self.instruments.enter(point);
        let mut guard = self
            .scopes
            .inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut changed = false;
        for entry in &updates.scopes {
            if let Some(pos) = guard.iter().position(|existing| existing.key == entry.key) {
                let is_last = pos + 1_usize == guard.len();
                let same_scope = guard
                    .get(pos)
                    .is_some_and(|existing| existing.scope == entry.scope);
                if is_last && same_scope {
                    continue;
                }
                let _removed = guard.remove(pos);
            }
            guard.push(entry.clone());
            changed = true;
        }
        if guard.len() > KEPT_SCOPES {
            let excess = guard.len() - KEPT_SCOPES;
            let _drained = guard.drain(..excess);
            changed = true;
        }
        let outcome = if changed {
            CacheOutcome::Written
        } else {
            CacheOutcome::Unchanged
        };
        let count = guard.len();
        drop(guard);
        self.instruments.outcome(point, OutcomeName::from(outcome));
        let counts = [MeasurementCount {
            name: CountName::from(CacheCount::Scopes),
            value: CountAmount::from(u64::try_from(count).unwrap_or(u64::MAX)),
        }];
        self.instruments.leave(start, &counts);
        Ok(())
    }

    fn build_identity(&self) -> Result<BuildIdentityLookup, CacheError> {
        Ok(BuildIdentityLookup::Absent)
    }
}
