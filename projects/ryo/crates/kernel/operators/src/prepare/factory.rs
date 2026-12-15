//! Bind the logical planner to its selected kernels, dictionary and relation catalog.
use super::concepts::binding::interface::BindingServicePort;
use super::concepts::demands::interface::DemandsServicePort;
use super::concepts::prefix_compilation::interface::PrefixCompilationServicePort;
use super::concepts::stop_meta::interface::StopMetaServicePort;
use super::concepts::subgraph::interface::SubgraphServicePort;
use super::interface::PrepareServicePort;
use super::service::PrepareService;
use crate::kernel_prepare::interface::KernelPrepareServicePort;
use instrumentation::Instruments;

/// Use the same kernel selection to resolve shapes and bind the resulting recipes.
///
/// ```compile_fail,E0603
/// use ryo_operators::prepare::service::PrepareService;
/// ```
pub fn new(
    kernels: impl KernelPrepareServicePort,
    binding: impl BindingServicePort,
    demands: impl DemandsServicePort,
    stops: impl StopMetaServicePort,
    subgraphs: impl SubgraphServicePort,
    prefixes: impl PrefixCompilationServicePort + Sync,
    instruments: impl Instruments,
) -> impl PrepareServicePort {
    PrepareService::new(
        kernels,
        binding,
        demands,
        stops,
        subgraphs,
        prefixes,
        instruments,
    )
}
