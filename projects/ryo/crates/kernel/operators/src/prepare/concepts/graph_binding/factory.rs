//! Bind graph inputs using the selected relation catalog.
use super::interface::GraphBindingServicePort;
use super::service::GraphBindingService;
use crate::kernel_prepare::interface::KernelPrepareServicePort;
use crate::prepare::concepts::demands::interface::DemandsServicePort;
use instrumentation::Instruments;
use ryo_relations::catalog::interface::CatalogServicePort;

/// Bind graph inputs using the selected relation catalog.
pub fn new<I, C>(
    kernels: impl KernelPrepareServicePort,
    demands: impl DemandsServicePort,
    catalog: C,
    instruments: I,
) -> impl GraphBindingServicePort
where
    I: Instruments,
    C: CatalogServicePort + Sync,
{
    GraphBindingService::new(kernels, demands, catalog, instruments)
}
