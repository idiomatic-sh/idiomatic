//! Bind the unified `query` use case to its application pipeline, memory, headings, decode, and
//! budget collaborators.

use super::interface::QueryUseCase;
use super::types::{QueryDiagnostic, SelectedHeadings};
use super::use_case::{QueryEnv, QueryUseCaseImpl};
use crate::application::budget::interface::BudgetServicePort;
use crate::application::pipeline::interface::PipelineServicePort;
use crate::domain::decode::interface::DecodeServicePort;
use crate::outbound::memory::interface::MemoryOutboundPort;
use crate::outbound::memory::types::SelectedMemory;
use crate::outbound::query_headings::interface::QueryHeadingsOutboundPort;
use core::marker::PhantomData;
use instrumentation::Instruments;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;
use ryo_table::table::types::ColumnName;

/// Type-level witness binding concrete collaborator ports to [`QueryEnv`].
struct QueryPorts<P, M, H, F, D, B, I>(
    PhantomData<P>,
    PhantomData<M>,
    PhantomData<H>,
    PhantomData<F>,
    PhantomData<D>,
    PhantomData<B>,
    PhantomData<I>,
);

impl<P, M, H, F, D, B, I> QueryEnv for QueryPorts<P, M, H, F, D, B, I>
where
    P: PipelineServicePort,
    M: MemoryOutboundPort,
    H: QueryHeadingsOutboundPort,
    F: Fn(&RyoQlQuery) -> Result<Vec<ColumnName>, QueryDiagnostic> + Send + Sync,
    D: DecodeServicePort,
    B: BudgetServicePort,
    I: Instruments,
{
    type Pipeline = P;
    type Memory = M;
    type Headings = H;
    type CustomHeadings = F;
    type Decode = D;
    type Budget = B;
    type Instruments = I;
}

/// Retain the session pipeline, memory guard, headings resolver, decoder, and recorder.
#[must_use = "invoke the query use case"]
pub(crate) fn new<P, M, H, F, D, B, I>(
    pipeline: P,
    memory: SelectedMemory<M>,
    headings: SelectedHeadings<H, F>,
    decode: D,
    budget: B,
    instruments: I,
) -> impl QueryUseCase
where
    P: PipelineServicePort,
    M: MemoryOutboundPort,
    H: QueryHeadingsOutboundPort,
    F: Fn(&RyoQlQuery) -> Result<Vec<ColumnName>, QueryDiagnostic> + Send + Sync,
    D: DecodeServicePort,
    B: BudgetServicePort,
    I: Instruments,
{
    QueryUseCaseImpl::<QueryPorts<P, M, H, F, D, B, I>>::new(
        pipeline,
        memory,
        headings,
        decode,
        budget,
        instruments,
    )
}
