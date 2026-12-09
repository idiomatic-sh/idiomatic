//! Store-backed [`KeptRunPort`] adapter opening snapshots and publishing merged scope changes.

use super::super::super::super::cache::interface::CachePort;
use crate::outbound::cache::constants::MAX_KEPT_SCOPES;
use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::types::{Kept, KeptEntry, KeptKey};
use crate::outbound::kept_run::interface::{KeptCall, KeptRunPort};
use crate::outbound::kept_run::types::{
    KeptLookup, KeptRunCount, KeptRunOutcome, KeptRunPoint, ScopeChange,
};
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, OutcomeName, PointName,
};

/// Call-local owned snapshot handle returned by [`KeptRunCachedAdapter::lookup`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CachedCall {
    /// Snapshot read once at the start of the runnable batch.
    snapshot: Kept,
}

impl KeptCall for CachedCall {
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

/// Store-backed [`KeptRunPort`] adapter delegating reads and publications to a [`CachePort`].
#[derive(Debug)]
pub(crate) struct KeptRunCachedAdapter<C, I> {
    /// Injected findings store.
    cache: C,
    /// Injected measurement kit.
    instruments: I,
}

impl<C, I> KeptRunCachedAdapter<C, I> {
    /// Builds a cached kept-run adapter over `cache` and `instruments`.
    #[must_use = "use the constructed cached kept-run adapter as a KeptRunPort"]
    pub(crate) const fn new(cache: C, instruments: I) -> Self {
        Self { cache, instruments }
    }
}

impl<C: CachePort, I: Instruments> KeptRunPort for KeptRunCachedAdapter<C, I> {
    type Call<'a>
        = CachedCall
    where
        Self: 'a;

    fn lookup(&self) -> Result<Self::Call<'_>, CacheError> {
        let point = PointName::from(KeptRunPoint::Lookup);
        let start = self.instruments.enter(point);
        match self.cache.read() {
            Ok(snapshot) => {
                let count = snapshot.scopes.len();
                self.instruments
                    .outcome(point, OutcomeName::from(KeptRunOutcome::Opened));
                let counts = [MeasurementCount {
                    name: CountName::from(KeptRunCount::Scopes),
                    value: CountAmount::from(u64::try_from(count).unwrap_or(u64::MAX)),
                }];
                self.instruments.leave(start, &counts);
                Ok(CachedCall { snapshot })
            }
            Err(err) => {
                self.instruments
                    .outcome(point, OutcomeName::from(KeptRunOutcome::Refused));
                self.instruments.leave(start, &[]);
                Err(err)
            }
        }
    }

    fn keep<'a, F>(&'a self, call: Self::Call<'a>, mut changed: F) -> Result<(), CacheError>
    where
        F: FnMut(&mut Vec<ScopeChange>),
    {
        let point = PointName::from(KeptRunPoint::Keep);
        let start = self.instruments.enter(point);
        drop(call);

        let mut pending = Vec::new();
        changed(&mut pending);
        if pending.is_empty() {
            self.instruments
                .outcome(point, OutcomeName::from(KeptRunOutcome::Skipped));
            self.instruments.leave(start, &[]);
            return Ok(());
        }

        let mut scopes: Vec<KeptEntry> = Vec::with_capacity(pending.len().min(MAX_KEPT_SCOPES));
        for change in pending {
            scopes.retain(|existing| existing.key != change.key);
            scopes.push(KeptEntry {
                key: change.key,
                scope: change.scope,
            });
        }
        if scopes.len() > MAX_KEPT_SCOPES {
            let excess = scopes.len() - MAX_KEPT_SCOPES;
            let _drained = scopes.drain(..excess);
        }

        let count = scopes.len();
        let updates = Kept { scopes };
        match self.cache.keep(&updates) {
            Ok(()) => {
                self.instruments
                    .outcome(point, OutcomeName::from(KeptRunOutcome::Published));
                let counts = [MeasurementCount {
                    name: CountName::from(KeptRunCount::Scopes),
                    value: CountAmount::from(u64::try_from(count).unwrap_or(u64::MAX)),
                }];
                self.instruments.leave(start, &counts);
                Ok(())
            }
            Err(err) => {
                self.instruments
                    .outcome(point, OutcomeName::from(KeptRunOutcome::Refused));
                self.instruments.leave(start, &[]);
                Err(err)
            }
        }
    }
}
