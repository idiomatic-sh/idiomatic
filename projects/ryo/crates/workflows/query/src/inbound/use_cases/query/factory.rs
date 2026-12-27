//! Bind caller-selected sealed executables, engines, and recorder ports into query workflows.

use super::interface::QueryUseCase;
use super::multi_file::{MultiFileQueryUseCase, MultiFileQueryUseCaseImpl};
use super::parallel::ParallelQueryUseCaseImpl;
use super::sealed::{SealedMultiFileQuery, SealedQuery};
use super::types::{BatchCache, ExecutionWorkers};
use super::use_case::QueryUseCaseImpl;
use instrumentation::Instruments;
use ryo_engine::execute::interface::ExecuteServicePort;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
use ryo_operators::compare::interface::CompareServicePort;

/// Construct the sequential batch query use-case service.
pub(crate) fn new(
    engine: impl ExecuteServicePort,
    instruments: impl Instruments,
) -> impl QueryUseCase {
    QueryUseCaseImpl::new(engine, instruments)
}

/// Construct a multi-worker, warm-cached batch query use-case service from a [`SealedQuery`].
pub(crate) fn new_parallel<P>(
    sealed: SealedQuery<P>,
    workers: ExecutionWorkers,
    cache: BatchCache,
    instruments: impl Instruments,
) -> impl QueryUseCase
where
    P: SyntaxTreeProviderServicePort + PolicyServicePort + Send + Sync,
{
    ParallelQueryUseCaseImpl::new(sealed, workers, cache, instruments)
}

/// Construct a 2-stage multi-file query use case from a [`SealedMultiFileQuery`].
pub(crate) fn new_multi_file<P>(
    sealed: SealedMultiFileQuery<P>,
    compare_service: impl CompareServicePort,
    workers: ExecutionWorkers,
    instruments: impl Instruments,
) -> impl MultiFileQueryUseCase
where
    P: SyntaxTreeProviderServicePort + PolicyServicePort + Send + Sync,
{
    MultiFileQueryUseCaseImpl::new(sealed, compare_service, workers, instruments)
}
