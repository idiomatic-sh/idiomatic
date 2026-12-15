//! Contract for the `query` inbound use case.
use super::super::rows::interface::RowsUseCase;
use super::super::rows::types::{RowsEnv, RowsPorts};
use super::errors::QueryError;
use super::types::{PipelineEnv, PipelineParts};
use crate::application::pipeline::interface::PipelineServicePort;
use crate::application::pipeline::types::{CorpusQueryRequest, QueryReport, UnclaimedPolicy};
use crate::{MemoryBytes, MemoryOutboundPort, QueryHeadingsOutboundPort, SchedulerOutboundPort};
use instrumentation::Instruments;
use ryo_engine::cross_file::interface::RuleBudgetServicePort;
use ryo_engine::{CrossFileSpread, RowKeeping};
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Executes a batch of query requests over repository corpora, answering one report or refusal per
/// request in original request order.
pub trait QueryUseCase: Send + Sync {
    /// Runs every request in `requests` as one coordinated job and answers one `Result` per slot.
    fn query(&self, requests: Vec<CorpusQueryRequest>) -> Vec<Result<QueryReport, QueryError>>;
}

/// Select a workflow operation using only dependencies already supplied to the factory.
pub trait QueryFactoryServicePort<Inputs>: Sized {
    /// Bind one reusable pipeline with explicit row and unclaimed-file policies.
    #[must_use = "execute batches with this pipeline"]
    fn pipeline<E>(self) -> impl PipelineServicePort
    where
        E: PipelineEnv,
        Inputs: Into<(PipelineParts<E>, RowKeeping, UnclaimedPolicy)>;

    /// Build the findings pipeline with one row per key and ignore unclaimed files.
    #[must_use = "invoke the constructed query use case"]
    fn bind_findings<E>(self) -> impl QueryUseCase
    where
        E: PipelineEnv,
        Inputs: Into<PipelineParts<E>>;

    /// Execute queries with the supplied pipeline and recorder.
    #[must_use = "invoke the constructed query use case"]
    fn query<P, I>(self) -> impl QueryUseCase
    where
        P: PipelineServicePort,
        I: Instruments,
        Inputs: Into<(P, I)>;

    /// Build the table pipeline with every row retained and unclaimed files reported.
    #[must_use = "invoke the constructed rows use case"]
    fn bind_rows<E>(self) -> impl RowsUseCase
    where
        E: RowsEnv,
        Inputs: Into<(RowsPorts<E>, E::Instruments)>;

    /// Bind the supplied pipeline to memory checks and table projection.
    #[must_use = "invoke the constructed rows use case"]
    fn rows<P, M, H, I>(self) -> impl RowsUseCase
    where
        P: PipelineServicePort,
        M: MemoryOutboundPort,
        H: QueryHeadingsOutboundPort,
        I: Instruments,
        Inputs: Into<(P, M, H, I)>;

    /// Check resident memory against the cap captured by the caller for this run.
    ///
    /// The implementation stays private to the query workflow.
    ///
    /// ```compile_fail,E0603
    /// use ryo_query::application::budget::service::BudgetService;
    /// ```
    #[must_use = "Supply this budget to the cross-file engine."]
    fn budget<M, I>(self) -> impl RuleBudgetServicePort
    where
        M: MemoryOutboundPort,
        I: Instruments,
        Inputs: Into<(M, MemoryBytes, I)>;

    /// Dispatch the engine's cross-file jobs through the selected scheduler and recorder.
    ///
    /// The concrete service stays inside this workflow.
    ///
    /// ```compile_fail,E0603
    /// use ryo_query::application::spread::service::SpreadService;
    /// ```
    #[must_use = "Supply this spread to the cross-file engine."]
    fn spread<T, S, I>(self) -> impl CrossFileSpread<T>
    where
        T: WorkerTablesServicePort,
        S: SchedulerOutboundPort,
        I: Instruments,
        Inputs: Into<(S, I)>;
}
