//! Composition constructor for [`PackKeyServicePort`].

use super::interface::PackKeyServicePort;
use super::service::PackKeyService;
use crate::domain::pack_cache::concepts::pack_relations::interface::PackRelationsServicePort;
use instrumentation::Instruments;
use ryo_relations::catalog::interface::CatalogServicePort;

/// Construct a [`PackKeyServicePort`] bound to the active relation numbering, canonical catalog, and recorder.
pub(crate) fn new<C, V, I>(
    catalog: C,
    canonical: V,
    instruments: I,
) -> impl PackKeyServicePort<Instruments = I>
where
    C: PackRelationsServicePort,
    V: CatalogServicePort + Send + Sync,
    I: Instruments,
{
    PackKeyService::new(catalog, canonical, instruments)
}
