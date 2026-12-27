//! Edge composition for sealed single-file, parallel/cached, and multi-file SDK query entries.

use super::compile::{CompiledMultiFileQuery, CompiledQuery};
#[cfg(test)]
use super::interface::RunEntryServicePort;
use super::interface::{MultiFileRunEntryServicePort, StreamRunEntryServicePort};
use super::schemas;
use super::types::{MultiFileRunConfig, RunConfig};
use instrumentation::Instruments;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
#[cfg(test)]
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::multi_file::MultiFileQueryUseCase;

/// Wire a query workflow into the `query run` SDK entry (internal composition boundary).
#[cfg(test)]
pub(crate) const fn build(operation: impl QueryUseCase) -> impl RunEntryServicePort {
    super::factory::new(operation)
}

/// Wire a multi-file query workflow into the multi-file SDK entry (internal composition boundary).
pub(crate) const fn build_multi_file(
    operation: impl MultiFileQueryUseCase,
) -> impl MultiFileRunEntryServicePort {
    super::factory::new_multi_file(operation)
}

/// Compose a sealed [`CompiledQuery`] and caller-selected [`RunConfig`] into a [`StreamRunEntryServicePort`].
pub(crate) fn build_compiled<P, I>(
    program: CompiledQuery<P>,
    config: RunConfig<I>,
) -> impl StreamRunEntryServicePort
where
    P: SyntaxTreeProviderServicePort + PolicyServicePort + Send + Sync,
    I: Instruments,
{
    let workflow = ryo_query::factory::new_parallel(
        program.into_sealed(),
        schemas::to_core_workers(config.workers),
        schemas::to_core_cache(config.cache),
        config.instruments,
    );
    super::factory::new_streaming(workflow)
}

/// Compose a sealed [`CompiledMultiFileQuery`] and caller-selected [`MultiFileRunConfig`] into a [`MultiFileRunEntryServicePort`].
pub(crate) fn build_compiled_multi_file<P, I>(
    program: CompiledMultiFileQuery<P>,
    config: MultiFileRunConfig<I>,
) -> impl MultiFileRunEntryServicePort
where
    P: SyntaxTreeProviderServicePort + PolicyServicePort + Send + Sync,
    I: Instruments,
{
    let compare_service = ryo_operators::compare::factory::new(config.instruments.clone());
    let workflow = ryo_query::factory::new_multi_file(
        program.into_sealed(),
        compare_service,
        schemas::to_core_workers(config.workers),
        config.instruments,
    );
    build_multi_file(workflow)
}
