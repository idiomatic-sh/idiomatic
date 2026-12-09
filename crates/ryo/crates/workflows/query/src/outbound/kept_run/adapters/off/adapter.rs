//! Zero-cost disabled [`KeptRunPort`] adapter.

use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::types::KeptKey;
use crate::outbound::kept_run::interface::{KeptCall, KeptRunPort};
use crate::outbound::kept_run::types::{KeptLookup, KeptRunOutcome, KeptRunPoint, ScopeChange};
use instrumentation::{Instruments, OutcomeName, PointName};

/// Zero-sized call handle returned by [`KeptRunOffAdapter`]; every lookup answers [`KeptLookup::Miss`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct OffCall;

impl KeptCall for OffCall {
    fn find(&self, _key: &KeptKey) -> KeptLookup {
        KeptLookup::Miss
    }

    fn find_file(&self, _scope: &KeptKey, _file: &KeptKey) -> KeptLookup {
        KeptLookup::Miss
    }
}

/// Disabled [`KeptRunPort`] adapter skipping all hashing and store access.
#[derive(Debug)]
pub(crate) struct KeptRunOffAdapter<I> {
    /// Injected measurement kit.
    instruments: I,
}

impl<I> KeptRunOffAdapter<I> {
    /// Builds a disabled kept-run adapter.
    #[must_use = "use the constructed off kept-run adapter as a KeptRunPort"]
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> KeptRunPort for KeptRunOffAdapter<I> {
    type Call<'a>
        = OffCall
    where
        Self: 'a;

    fn lookup(&self) -> Result<Self::Call<'_>, CacheError> {
        let point = PointName::from(KeptRunPoint::Lookup);
        let start = self.instruments.enter(point);
        self.instruments
            .outcome(point, OutcomeName::from(KeptRunOutcome::Skipped));
        self.instruments.leave(start, &[]);
        Ok(OffCall)
    }

    fn keep<'a, F>(&'a self, _call: Self::Call<'a>, _changed: F) -> Result<(), CacheError>
    where
        F: FnMut(&mut Vec<ScopeChange>),
    {
        let point = PointName::from(KeptRunPoint::Keep);
        let start = self.instruments.enter(point);
        self.instruments
            .outcome(point, OutcomeName::from(KeptRunOutcome::Skipped));
        self.instruments.leave(start, &[]);
        Ok(())
    }
}
