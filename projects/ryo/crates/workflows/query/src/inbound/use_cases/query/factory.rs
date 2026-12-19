//! Bind the unified `query` use case to its application pipeline, headings, decode, and
//! unified budget collaborators.

use super::interface::QueryUseCase;
use super::types::{QueryDiagnostic, SelectedHeadings};
use super::use_case::{QueryEnv, QueryUseCaseImpl};
use crate::application::budget::interface::BudgetServicePort;
use crate::application::pipeline::interface::PipelineServicePort;
use crate::domain::decode::interface::DecodeServicePort;
use crate::outbound::query_headings::interface::QueryHeadingsOutboundPort;
use core::marker::PhantomData;
use instrumentation::Instruments;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;
use ryo_table::table::types::ColumnName;

/// Type-level witness binding concrete collaborator ports to [`QueryEnv`].
struct QueryPorts<P, H, F, D, B, I>(
    PhantomData<P>,
    PhantomData<H>,
    PhantomData<F>,
    PhantomData<D>,
    PhantomData<B>,
    PhantomData<I>,
);

impl<P, H, F, D, B, I> QueryEnv for QueryPorts<P, H, F, D, B, I>
where
    P: PipelineServicePort,
    H: QueryHeadingsOutboundPort,
    F: Fn(&RyoQlQuery) -> Result<Vec<ColumnName>, QueryDiagnostic> + Send + Sync,
    D: DecodeServicePort,
    B: BudgetServicePort,
    I: Instruments,
{
    type Pipeline = P;
    type Headings = H;
    type CustomHeadings = F;
    type Decode = D;
    type Budget = B;
    type Instruments = I;
}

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
    P: PipelineServicePort,
    H: QueryHeadingsOutboundPort,
    F: Fn(&RyoQlQuery) -> Result<Vec<ColumnName>, QueryDiagnostic> + Send + Sync,
    D: DecodeServicePort,
    B: BudgetServicePort,
    I: Instruments,
{
    QueryUseCaseImpl::<QueryPorts<P, H, F, D, B, I>>::new(
        pipeline,
        headings,
        decode,
        budget,
        instruments,
    )
}
