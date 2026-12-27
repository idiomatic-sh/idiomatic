//! Bind caller-selected sealed executables and recorder ports into query workflows.

use super::interface::StreamingQueryUseCase;
use super::multi_file::{MultiFileQueryUseCase, MultiFileQueryUseCaseImpl};
use super::sealed::{SealedMultiFileQuery, SealedQuery};
use super::types::{BatchCache, ExecutionWorkers};
use super::use_case::QueryUseCaseImpl;
use instrumentation::Instruments;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
use ryo_operators::compare::interface::CompareServicePort;

/// Construct a single-worker, uncached batch query use case from a [`SealedQuery`].
pub(crate) fn new<P>(
    sealed: SealedQuery<P>,
    instruments: impl Instruments,
) -> impl StreamingQueryUseCase
where
    P: SyntaxTreeProviderServicePort + PolicyServicePort + Send + Sync,
{
    QueryUseCaseImpl::new(
        sealed,
        ExecutionWorkers::Single,
        BatchCache::Off,
        instruments,
    )
}

/// Construct a multi-worker, warm-cached, streaming batch query use case from a [`SealedQuery`].
pub(crate) fn new_parallel<P>(
    sealed: SealedQuery<P>,
    workers: ExecutionWorkers,
    cache: BatchCache,
    instruments: impl Instruments,
) -> impl StreamingQueryUseCase
where
    P: SyntaxTreeProviderServicePort + PolicyServicePort + Send + Sync,
{
    QueryUseCaseImpl::new(sealed, workers, cache, instruments)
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
