//! Fallback [`RefusalOutboundPort`] adapter returning [`Refusal::Unspanned`].

use crate::outbound::refusal::interface::RefusalOutboundPort;
use crate::outbound::refusal::types::{Refusal, RefusalOutcome, RefusalPoint};
use instrumentation::{Instruments, OutcomeName, PointName};
use ryo_relations::description::types::HostedRelation;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;

/// Fallback [`RefusalOutboundPort`] adapter used when no external validator edge is wired.
#[derive(Debug)]
pub(super) struct RefusalUnspannedAdapter<I> {
    /// Injected measurement kit.
    instruments: I,
}

impl<I> RefusalUnspannedAdapter<I> {
    /// Builds an unspanned refusal adapter with its measurement kit.
    #[must_use = "use the constructed unspanned refusal adapter as a RefusalOutboundPort"]
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> RefusalOutboundPort for RefusalUnspannedAdapter<I> {
    fn refusal(&self, query: &RyoQlQuery, hosted: &[HostedRelation]) -> Refusal {
        let _: &RyoQlQuery = query;
        let _: &[HostedRelation] = hosted;
        let point = PointName::from(RefusalPoint::Explain);
        let start = self.instruments.enter(point);
        self.instruments
            .outcome(point, OutcomeName::from(RefusalOutcome::Unspanned));
        self.instruments.leave(start, &[]);
        Refusal::Unspanned
    }
}
