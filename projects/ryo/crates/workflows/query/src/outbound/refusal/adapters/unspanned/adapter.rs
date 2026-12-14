//! Fallback [`RefusalPort`] adapter returning [`Refusal::Unspanned`].

use crate::outbound::refusal::interface::RefusalPort;
use crate::outbound::refusal::types::{Refusal, RefusalOutcome, RefusalPoint};
use instrumentation::{Instruments, OutcomeName, PointName};
use ryo_relations::description::types::HostedRelation;
use ryo_ryoql::RyoQlQuery;

/// Fallback [`RefusalPort`] adapter used when no external validator edge is wired.
#[derive(Debug)]
pub(crate) struct RefusalUnspannedAdapter<I> {
    /// Injected measurement kit.
    instruments: I,
}

impl<I> RefusalUnspannedAdapter<I> {
    /// Builds an unspanned refusal adapter with its measurement kit.
    #[must_use = "use the constructed unspanned refusal adapter as a RefusalPort"]
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> RefusalPort for RefusalUnspannedAdapter<I> {
    fn refusal(&self, _query: &RyoQlQuery, _hosted: &[HostedRelation]) -> Refusal {
        let point = PointName::from(RefusalPoint::Explain);
        let start = self.instruments.enter(point);
        self.instruments
            .outcome(point, OutcomeName::from(RefusalOutcome::Unspanned));
        self.instruments.leave(start, &[]);
        Refusal::Unspanned
    }
}
