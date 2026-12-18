//! Composition constructor for [`PackKeyServicePort`].

use super::interface::PackKeyServicePort;
use super::service::PackKeyService;
use crate::outbound::load::adapters::programs::concepts::pack_relations::interface::PackRelationsServicePort;
use instrumentation::Instruments;
use ryo_relations::catalog::interface::CatalogServicePort;

/// Construct a [`PackKeyServicePort`] bound to the active relation numbering, canonical catalog, and recorder.
pub(crate) fn new<
    C: PackRelationsServicePort,
    V: CatalogServicePort + Send + Sync,
    I: Instruments,
>(
    catalog: C,
    canonical: V,
    instruments: I,
) -> impl PackKeyServicePort<Instruments = I> {
    PackKeyService::new(catalog, canonical, instruments)
}
