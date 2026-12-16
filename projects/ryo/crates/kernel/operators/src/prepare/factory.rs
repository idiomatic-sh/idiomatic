//! Bind the logical planner to its selected kernels, dictionary and relation catalog.
use super::concepts::graph_binding::interface::GraphBindingServicePort;
use super::concepts::prefix_compilation::interface::PrefixCompilationServicePort;
use super::concepts::stop_meta::interface::StopMetaServicePort;
use super::concepts::subgraph::interface::SubgraphServicePort;
use super::interface::PrepareServicePort;
use super::service::PrepareService;
use instrumentation::Instruments;

/// Use the same kernel selection to resolve shapes and bind the resulting recipes.
///
/// ```compile_fail,E0603
/// use ryo_operators::prepare::service::PrepareService;
/// ```
pub fn new(
    binding: impl GraphBindingServicePort,
    stops: impl StopMetaServicePort,
    subgraphs: impl SubgraphServicePort,
    prefixes: impl PrefixCompilationServicePort + Sync,
    instruments: impl Instruments,
) -> impl PrepareServicePort {
    PrepareService::new(binding, stops, subgraphs, prefixes, instruments)
}
