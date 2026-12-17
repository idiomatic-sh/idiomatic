//! Select the relation metadata source and observation policy.
use super::interface::CatalogSnapshotServicePort;
use super::service::CatalogSnapshotService;
use instrumentation::Instruments;
use ryo_relations::catalog::interface::CatalogServicePort;

/// Retain the catalog used by this scan and the recorder shared by its workers.
pub fn new<C, I>(catalog: C, instruments: I) -> impl CatalogSnapshotServicePort
where
    C: CatalogServicePort,
    I: Instruments,
{
    CatalogSnapshotService::new(catalog, instruments)
}
