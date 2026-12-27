//! Bind caller-selected sealed executables and recorder ports for batch querying.

use crate::inbound::use_cases::query;
use crate::inbound::use_cases::query::interface::StreamingQueryUseCase;
use crate::inbound::use_cases::query::multi_file::MultiFileQueryUseCase;
use crate::inbound::use_cases::query::sealed::{SealedMultiFileQuery, SealedQuery};
use crate::inbound::use_cases::query::types::{BatchCache, ExecutionWorkers};
use instrumentation::Instruments;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
use ryo_operators::compare::interface::CompareServicePort;
use ryo_operators::direct_match::schema::ScreenMode;

/// Construct a single-worker, uncached structural batch query workflow from a [`SealedQuery`].
#[must_use = "use the query workflow to evaluate source batches against the sealed program"]
pub fn new<P>(sealed: SealedQuery<P>, instruments: impl Instruments) -> impl StreamingQueryUseCase
where
    P: SyntaxTreeProviderServicePort + Send + Sync,
{
    query::factory::new(sealed, instruments)
}

/// Construct a parallel, content-addressed warm-cached, streaming batch query workflow from a [`SealedQuery`].
#[must_use = "use the query workflow to evaluate source batches against the sealed program"]
pub fn new_parallel<P>(
    sealed: SealedQuery<P>,
    workers: ExecutionWorkers,
    cache: BatchCache,
    instruments: impl Instruments,
) -> impl StreamingQueryUseCase
where
    P: SyntaxTreeProviderServicePort + Send + Sync,
{
    query::factory::new_parallel(sealed, workers, cache, instruments)
}

/// Construct a parallel, content-addressed warm-cached, streaming batch query workflow with explicit [`ScreenMode`].
#[must_use = "use the query workflow to evaluate source batches against the sealed program"]
pub fn new_configured<P>(
    sealed: SealedQuery<P>,
    workers: ExecutionWorkers,
    cache: BatchCache,
    screen_mode: ScreenMode,
    instruments: impl Instruments,
) -> impl StreamingQueryUseCase
where
    P: SyntaxTreeProviderServicePort + Send + Sync,
{
    query::factory::new_configured(sealed, workers, cache, screen_mode, instruments)
}

/// Construct a 2-stage multi-file query workflow from a [`SealedMultiFileQuery`].
#[must_use = "use the multi-file workflow to evaluate Stage-1 extracts and Stage-2 comparisons"]
pub fn new_multi_file<P>(
    sealed: SealedMultiFileQuery<P>,
    compare_service: impl CompareServicePort,
    workers: ExecutionWorkers,
    instruments: impl Instruments,
) -> impl MultiFileQueryUseCase
where
    P: SyntaxTreeProviderServicePort + Send + Sync,
{
    query::factory::new_multi_file(sealed, compare_service, workers, instruments)
}
