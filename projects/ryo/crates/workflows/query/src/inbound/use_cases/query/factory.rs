//! Bind the unified `query` use case to its application pipeline, headings, decode, and
//! unified budget collaborators.

use super::interface::QueryUseCase;
use super::types::{
    QueryDiagnostic, QueryExecution, QueryOperationsReader, QueryOperationsServicePort,
    RowProjection, SelectedHeadings,
};
use super::use_case::QueryUseCaseImpl;
use crate::application::budget::interface::BudgetServicePort;
use crate::application::pipeline::interface::BatchServicePort;
use crate::domain::decode::interface::DecodeServicePort;
use crate::outbound::query_headings::interface::QueryHeadingsOutboundPort;
use instrumentation::Instruments;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;
use ryo_table::table::types::ColumnName;

/// Retain the session pipeline, headings resolver, decoder, unified budget guard, and recorder.
#[must_use = "invoke the query use case"]
pub(crate) fn new<P, H, F, D, B, I>(
    pipeline: P,
    headings: SelectedHeadings<H, F>,
    decode: D,
    budget: B,
    instruments: I,
) -> impl QueryUseCase
where
    P: BatchServicePort,
    H: QueryHeadingsOutboundPort,
    F: Fn(&RyoQlQuery) -> Result<Vec<ColumnName>, QueryDiagnostic> + Send + Sync,
    D: DecodeServicePort,
    B: BudgetServicePort,
    I: Instruments,
{
    QueryUseCaseImpl::new(pipeline, budget, headings, decode, instruments)
}

impl<P: BatchServicePort, B: BudgetServicePort, H: Send + Sync, D: DecodeServicePort>
    QueryOperationsServicePort
    for QueryOperationsReader<QueryExecution<P, B>, RowProjection<H, D>>
{
    type Batch = P;
    type Budget = B;
    type Decoder = D;
}
