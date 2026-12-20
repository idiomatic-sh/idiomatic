//! In-memory fake of the `cache` port for unit tests across the crate.

use super::super::constants::MAX_KEPT_SCOPES;
use super::super::errors::CacheError;
use super::super::interface::CacheOutboundPort;
use super::super::types::{BuildIdentityLookup, CachePersistence, Kept};
use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use std::sync::{Arc, Mutex, PoisonError};

/// Zero-cost local measurement kit for unit tests.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct NoopInstruments;

impl Instruments for NoopInstruments {
    type Start = ();

    fn enter(&self, _point: PointName) -> Self::Start {}

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Scripted failure state for [`CacheFake`].
#[derive(Clone, Debug)]
enum Fault {
    /// Normal in-memory retaining behavior.
    None,
    /// Fail every `read` with this error.
    OnRead(CacheError),
    /// Fail every `keep` with this error.
    OnKeep(CacheError),
}

/// Genuine in-memory fake implementing [`CacheOutboundPort`] with optional fault injection.
#[derive(Clone, Debug)]
pub(crate) struct CacheFake {
    /// Retained snapshot guarded for concurrent test access.
    kept: Arc<Mutex<Kept>>,
    /// Number of `keep` calls observed.
    keep_calls: Arc<Mutex<usize>>,
    /// Configured failure mode.
    fault: Fault,
}

impl CacheFake {
    /// Creates a fresh empty retaining fake.
    #[must_use = "use the CacheFake in port or use-case tests"]
    pub(crate) fn new() -> Self {
        Self {
            kept: Arc::new(Mutex::new(Kept::default())),
            keep_calls: Arc::new(Mutex::new(0_usize)),
            fault: Fault::None,
        }
    }

    /// Creates a fake whose `read` always fails with `error`.
    #[must_use = "use the failing CacheFake in error-path tests"]
    pub(crate) fn failing_read(error: CacheError) -> Self {
        Self {
            kept: Arc::new(Mutex::new(Kept::default())),
            keep_calls: Arc::new(Mutex::new(0_usize)),
            fault: Fault::OnRead(error),
        }
    }

    /// Creates a fake whose `keep` always fails with `error`.
    #[must_use = "use the failing CacheFake in error-path tests"]
    pub(crate) fn failing_keep(error: CacheError) -> Self {
        Self {
            kept: Arc::new(Mutex::new(Kept::default())),
            keep_calls: Arc::new(Mutex::new(0_usize)),
            fault: Fault::OnKeep(error),
        }
    }

    /// Returns how many times `keep` was invoked on this fake.
    #[must_use = "inspect the recorded keep call count"]
    pub(crate) fn keep_calls(&self) -> usize {
        *self
            .keep_calls
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

impl CacheOutboundPort for CacheFake {
    fn persistence(&self) -> CachePersistence {
        CachePersistence::Active
    }

    fn read(&self) -> Result<Kept, CacheError> {
        if let Fault::OnRead(err) = &self.fault {
            return Err(err.clone());
        }
        Ok(self
            .kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone())
    }

    fn keep(&self, updates: &Kept) -> Result<(), CacheError> {
        let mut calls = self
            .keep_calls
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *calls += 1_usize;
        drop(calls);

        if let Fault::OnKeep(err) = &self.fault {
            return Err(err.clone());
        }

        let mut guard = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        for entry in &updates.scopes {
            guard.scopes.retain(|existing| existing.key != entry.key);
            guard.scopes.push(entry.clone());
        }
        if guard.scopes.len() > MAX_KEPT_SCOPES {
            let excess = guard.scopes.len() - MAX_KEPT_SCOPES;
            let _drained = guard.scopes.drain(..excess);
        }
        drop(guard);
        Ok(())
    }

    fn build_identity(&self) -> Result<BuildIdentityLookup, CacheError> {
        Ok(BuildIdentityLookup::Absent)
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
