//! Compose typing and lowering sessions borrowing the caller's recorder.

use crate::lower::concepts::canonical;
use crate::lower::concepts::canonical::interface::{
    CanonicalServicePort, MergeKeyServicePort, ProjectionColumnsServicePort,
    ScanConditionServicePort,
};
use crate::lower::concepts::merge::interface::MergeSessionsServicePort;
use crate::lower::concepts::merge::service::{LogicalMerge, MergeSessions};
use crate::typing;
use crate::typing::concepts::calls::interface::CallsServicePort;
use crate::typing::concepts::select::interface::SelectServicePort;
use crate::typing::concepts::{
    calls, checks, conditions, graph, grouping, patterns, reshape, resolve, select,
};
use crate::typing::interface::{StatementTypingServicePort, TypingSessionsServicePort};
use crate::typing::service::TypingService;
use instrumentation::Instruments;
use ryo_operators::OperatorCatalog;
use ryo_relations::catalog::interface::Catalog;
use ryo_relations::catalog::interface::ResolveCatalog;
use ryo_relations::description::interface::DescribeColumns;
use ryo_relations::terms::interface::Terms;

/// Bind catalog lookup, vocabulary checks, the selected statement sessions and the query recorder.
#[must_use = "The typing service must be used to validate a query."]
pub const fn new<C, D, T, S>(
    catalog: C,
    description: D,
    terms: T,
    sessions: S,
) -> TypingService<C, D, T, S>
where
    C: ResolveCatalog + Send + Sync,
    D: DescribeColumns + Send + Sync,
    T: Terms + Send + Sync,
    S: TypingSessionsServicePort,
{
    TypingService::new(catalog, description, terms, sessions)
}

/// Use the standard RyoQL statement checks with the supplied recorder.
#[derive(Debug)]
pub struct QuerySessions<I>(pub I);

impl<I: Instruments> TypingSessionsServicePort for QuerySessions<I> {
    type Instruments = I;

    fn instruments(&self) -> &Self::Instruments {
        &self.0
    }

    fn session(&self) -> impl StatementTypingServicePort {
        let instruments = self.instruments();
        typing::factory::new(
            select(instruments),
            calls(instruments),
            checks::factory::new(instruments),
        )
    }
}

/// Bind select source resolution and condition typing to the same recorder.
pub(crate) fn select(instruments: &impl Instruments) -> impl SelectServicePort {
    select::factory::new(
        instruments,
        resolve::factory::new(instruments),
        conditions::factory::new(instruments),
    )
}

/// Bind all operator families for one dispatch table.
pub(crate) fn calls(instruments: &impl Instruments) -> impl CallsServicePort {
    calls::factory::new(
        instruments,
        graph::factory::new(instruments),
        grouping::factory::new(instruments),
        patterns::factory::new(instruments),
        reshape::factory::new(instruments),
    )
}

impl<C: Catalog, O: OperatorCatalog, I: Instruments> MergeSessionsServicePort<C, O, I>
    for MergeSessions<C, O, I>
{
    /// Bind a merge session to the planner's inputs and recorder.
    fn session(
        &self,
    ) -> LogicalMerge<
        '_,
        C,
        O,
        I,
        impl CanonicalServicePort
        + MergeKeyServicePort
        + ProjectionColumnsServicePort
        + ScanConditionServicePort,
    > {
        LogicalMerge::new(self, canonical::factory::new(self.as_ref()))
    }
}
