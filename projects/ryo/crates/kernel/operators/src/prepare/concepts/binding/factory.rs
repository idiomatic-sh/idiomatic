//! Bind graph inputs using the selected relation catalog.
use super::interface::BindingServicePort;
use super::service::BindingService;
use instrumentation::Instruments;
use ryo_relations::catalog::interface::CatalogServicePort;

/// Bind graph inputs using the selected relation catalog.
pub fn new<I, C>(catalog: C, instruments: I) -> impl BindingServicePort
where
    I: Instruments,
    C: CatalogServicePort + Sync,
{
    BindingService::new(catalog, instruments)
}
