//! Null [`CacheOutboundPort`] adapter discarding every update and always reading empty.

use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::interface::CacheOutboundPort;
use crate::outbound::cache::types::{
    BuildIdentityLookup, CacheOutcome, CachePersistence, CachePoint, Kept,
};
use instrumentation::{Instruments, OutcomeName, PointName};

/// Null [`CacheOutboundPort`] adapter used when persistence is disabled.
#[derive(Debug)]
pub(super) struct CacheDiscardAdapter<I> {
    /// Injected measurement kit.
    instruments: I,
}

impl<I> CacheDiscardAdapter<I> {
    /// Builds a discard cache adapter with its measurement kit.
    #[must_use = "use the constructed discard cache adapter as a CacheOutboundPort"]
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> CacheOutboundPort for CacheDiscardAdapter<I> {
    fn persistence(&self) -> CachePersistence {
        CachePersistence::Discard
    }

    fn read(&self) -> Result<Kept, CacheError> {
        let point = PointName::from(CachePoint::Read);
        let start = self.instruments.enter(point);
        self.instruments
            .outcome(point, OutcomeName::from(CacheOutcome::Empty));
        self.instruments.leave(start, &[]);
        Ok(Kept::default())
    }

    fn keep(&self, updates: &Kept) -> Result<(), CacheError> {
        let _: &Kept = updates;
        let point = PointName::from(CachePoint::Keep);
        let start = self.instruments.enter(point);
        self.instruments
            .outcome(point, OutcomeName::from(CacheOutcome::Unchanged));
        self.instruments.leave(start, &[]);
        Ok(())
    }

    fn build_identity(&self) -> Result<BuildIdentityLookup, CacheError> {
        Ok(BuildIdentityLookup::Absent)
    }
}
