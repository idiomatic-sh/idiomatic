//! The `check` port adapter forwarding to bound RyoQL check, summary, and locate operations.

use crate::outbound::check::interface::CheckOutboundPort;
use crate::outbound::check::types::CheckPoint;
use instrumentation::Instruments;
use ryo_ryoql::check::errors::CheckError;
use ryo_ryoql::check::types::{CheckedQuery, QueryRequest, QuerySummary};
use ryo_ryoql::query_tokens::types::{Attribution, QueryView};

/// Pass-through adapter bridging bound RyoQL front-check operations to [`CheckOutboundPort`].
///
/// The `validate.validate.{check,locate,summary}` measuring points are emitted by
/// the validator so every injected `CheckOutboundPort` implementation records them once.
#[derive(Debug)]
pub(super) struct CheckRyoqlAdapter<C, S, L, I> {
    /// Worker's bound front-check operation.
    check: C,
    /// Worker's bound summary operation.
    summary: S,
    /// Worker's bound unknown-kind location operation.
    locate: L,
    /// Worker measurements for calls into the bound operations.
    instruments: I,
}

impl<C, S, L, I> CheckRyoqlAdapter<C, S, L, I> {
    /// Bind the RyoQL check, summary, and locate operations to the adapter's recorder.
    #[must_use = "use the constructed check adapter as a CheckOutboundPort"]
    pub(super) const fn new(check: C, summary: S, locate: L, kit: I) -> Self {
        Self {
            check,
            summary,
            locate,
            instruments: kit,
        }
    }
}

impl<
    C: Fn(QueryRequest) -> Result<CheckedQuery, CheckError> + Send + Sync,
    S: Fn(&CheckedQuery) -> QuerySummary + Send + Sync,
    L: Fn(&CheckedQuery, QueryView<'_>) -> Attribution + Send + Sync,
    I: Instruments,
> CheckOutboundPort for CheckRyoqlAdapter<C, S, L, I>
{
    fn check(&self, request: QueryRequest) -> Result<CheckedQuery, CheckError> {
        self.instruments
            .measure(CheckPoint::Ryoql.into(), || (self.check)(request))
    }

    fn summary(&self, checked: &CheckedQuery) -> QuerySummary {
        (self.summary)(checked)
    }

    fn locate(&self, checked: &CheckedQuery, word: QueryView<'_>) -> Attribution {
        (self.locate)(checked, word)
    }
}
