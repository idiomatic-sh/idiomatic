//! Bind the logical planner to its selected kernels, dictionary and relation catalog.
use super::concepts::prefix_compilation::interface::PrefixCompilationServicePort;
use super::interface::PrepareServicePort;
use super::service::PrepareService;
use crate::kernel_prepare::interface::KernelPrepareServicePort;
use instrumentation::Instruments;
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_symbols::intern::interface::InternServicePort;

/// Use the same kernel selection to resolve shapes and bind the resulting recipes.
///
/// ```compile_fail,E0603
/// use ryo_operators::prepare::service::PrepareService;
/// ```
pub fn new(
    kernels: impl KernelPrepareServicePort,
    dictionaries: impl InternServicePort,
    catalog: impl CatalogServicePort + Sync,
    prefixes: impl PrefixCompilationServicePort + Sync,
    instruments: impl Instruments,
) -> impl PrepareServicePort {
    PrepareService::new(kernels, dictionaries, catalog, prefixes, instruments)
}
