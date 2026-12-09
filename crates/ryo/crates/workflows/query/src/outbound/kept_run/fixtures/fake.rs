//! In-memory fake of the `kept_run` port for core unit tests.

use super::super::interface::{KeptCall, KeptRunPort};
use super::super::types::{KeptLookup, ScopeChange};
use crate::outbound::cache::constants::MAX_KEPT_SCOPES;
use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::types::{Kept, KeptEntry, KeptKey};
use std::sync::{Arc, Mutex, PoisonError};

/// Snapshot handle returned by [`KeptRunFake::lookup`].
#[derive(Clone, Debug)]
pub(crate) struct FakeKeptCall {
    /// Cloned snapshot captured when `lookup` ran.
    snapshot: Kept,
}

impl KeptCall for FakeKeptCall {
    fn find(&self, key: &KeptKey) -> KeptLookup {
        match self.snapshot.scopes.iter().find(|entry| &entry.key == key) {
            Some(entry) => KeptLookup::Hit(entry.scope.whole.clone()),
            None => KeptLookup::Miss,
        }
    }

    fn find_file(&self, scope: &KeptKey, file: &KeptKey) -> KeptLookup {
        let Some(entry) = self
            .snapshot
            .scopes
            .iter()
            .find(|candidate| &candidate.key == scope)
        else {
            return KeptLookup::Miss;
        };
        match entry.scope.files.get(file) {
            Some(record) => KeptLookup::Hit(record.clone()),
            None => KeptLookup::Miss,
        }
    }
}

/// Optional failure mode for [`KeptRunFake`].
#[derive(Clone, Debug)]
enum Fault {
    /// Normal in-memory retaining behavior.
    None,
    /// Fail `lookup` with this error.
    OnLookup(CacheError),
    /// Fail `keep` with this error.
    OnKeep(CacheError),
}

/// Genuine in-memory fake implementing [`KeptRunPort`].
#[derive(Clone, Debug)]
pub(crate) struct KeptRunFake {
    /// Retained scopes guarded across calls.
    kept: Arc<Mutex<Kept>>,
    /// Configured failure injection.
    fault: Fault,
}

impl KeptRunFake {
    /// Creates an empty retaining fake.
    #[must_use = "use KeptRunFake in unit tests"]
    pub(crate) fn new() -> Self {
        Self {
            kept: Arc::new(Mutex::new(Kept::default())),
            fault: Fault::None,
        }
    }

    /// Creates a fake whose `lookup` fails with `error`.
    #[must_use = "use the failing KeptRunFake in error tests"]
    pub(crate) fn failing_lookup(error: CacheError) -> Self {
        Self {
            kept: Arc::new(Mutex::new(Kept::default())),
            fault: Fault::OnLookup(error),
        }
    }

    /// Creates a fake whose `keep` fails with `error`.
    #[must_use = "use the failing KeptRunFake in error tests"]
    pub(crate) fn failing_keep(error: CacheError) -> Self {
        Self {
            kept: Arc::new(Mutex::new(Kept::default())),
            fault: Fault::OnKeep(error),
        }
    }
}

impl KeptRunPort for KeptRunFake {
    type Call<'a>
        = FakeKeptCall
    where
        Self: 'a;

    fn lookup(&self) -> Result<Self::Call<'_>, CacheError> {
        if let Fault::OnLookup(err) = &self.fault {
            return Err(err.clone());
        }
        let snapshot = self
            .kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        Ok(FakeKeptCall { snapshot })
    }

    fn keep<'a, F>(&'a self, _call: Self::Call<'a>, mut changed: F) -> Result<(), CacheError>
    where
        F: FnMut(&mut Vec<ScopeChange>),
    {
        if let Fault::OnKeep(err) = &self.fault {
            return Err(err.clone());
        }
        let mut updates = Vec::new();
        changed(&mut updates);
        if updates.is_empty() {
            return Ok(());
        }
        let mut guard = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        for change in updates {
            guard.scopes.retain(|existing| existing.key != change.key);
            guard.scopes.push(KeptEntry {
                key: change.key,
                scope: change.scope,
            });
        }
        if guard.scopes.len() > MAX_KEPT_SCOPES {
            let excess = guard.scopes.len() - MAX_KEPT_SCOPES;
            let _drained = guard.scopes.drain(..excess);
        }
        drop(guard);
        Ok(())
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
