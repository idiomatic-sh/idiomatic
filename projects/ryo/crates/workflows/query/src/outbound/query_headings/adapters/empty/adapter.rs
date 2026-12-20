//! Fallback [`QueryHeadingsOutboundPort`] adapter verifying non-blank query text and returning empty headings.
use crate::outbound::query_headings::errors::QueryHeadingsError;
use crate::outbound::query_headings::interface::QueryHeadingsOutboundPort;
use crate::outbound::query_headings::types::{
    QueryHeadings, QueryHeadingsCount, QueryHeadingsOutcome, QueryHeadingsPoint,
};
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, OutcomeName, PointName,
};
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;

/// Fallback [`QueryHeadingsOutboundPort`] adapter used when no external validator/planner edge is wired.
#[derive(Debug)]
pub(super) struct QueryHeadingsEmptyAdapter<I> {
    /// Injected measurement kit.
    instruments: I,
}

impl<I> QueryHeadingsEmptyAdapter<I> {
    /// Builds an empty query-headings adapter with its measurement kit.
    #[must_use = "use the constructed empty query-headings adapter as a QueryHeadingsOutboundPort"]
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> QueryHeadingsOutboundPort for QueryHeadingsEmptyAdapter<I> {
    fn headings(&self, query: &RyoQlQuery) -> Result<QueryHeadings, QueryHeadingsError> {
        let point = PointName::from(QueryHeadingsPoint::Resolve);
        let start = self.instruments.enter(point);
        if <&str>::from(QueryView::from(query)).trim().is_empty() {
            self.instruments
                .outcome(point, OutcomeName::from(QueryHeadingsOutcome::Refused));
            self.instruments.leave(start, &[]);
            return Err(QueryHeadingsError::BlankQuery);
        }
        self.instruments
            .outcome(point, OutcomeName::from(QueryHeadingsOutcome::Resolved));
        let counts = [MeasurementCount {
            name: CountName::from(QueryHeadingsCount::Headings),
            value: CountAmount::from(0_u64),
        }];
        self.instruments.leave(start, &counts);
        Ok(QueryHeadings::default())
    }
}
