//! Bounded in-memory [`CachePort`] adapter for in-process reuse.

use super::constants::KEPT_SCOPES;
use super::types::KeptScopes;
use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::interface::CachePort;
use crate::outbound::cache::types::{CacheCount, CacheOutcome, CachePoint, Kept};
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, OutcomeName, PointName,
};
use std::sync::PoisonError;

/// In-process [`CachePort`] adapter keeping at most [`KEPT_SCOPES`] scopes.
#[derive(Debug)]
pub(crate) struct CacheMemoryAdapter<I> {
    /// Bounded retained scopes owned by this adapter instance.
    scopes: KeptScopes,
    /// Injected measurement kit.
    instruments: I,
}

impl<I> CacheMemoryAdapter<I> {
    /// Builds an empty in-memory cache adapter.
    #[must_use = "use the constructed memory cache adapter as a CachePort"]
    pub(crate) fn new(instruments: I) -> Self {
        Self {
            scopes: KeptScopes::default(),
            instruments,
        }
    }
}

impl<I: Instruments> CachePort for CacheMemoryAdapter<I> {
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
        let before = guard.clone();
        for entry in &updates.scopes {
            guard.retain(|existing| existing.key != entry.key);
            guard.push(entry.clone());
        }
        if guard.len() > KEPT_SCOPES {
            let excess = guard.len() - KEPT_SCOPES;
            let _drained = guard.drain(..excess);
        }
        let outcome = if *guard == before {
            CacheOutcome::Unchanged
        } else {
            CacheOutcome::Written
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
}
