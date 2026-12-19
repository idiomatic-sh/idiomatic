//! Bind the `npm` adapter to the worker.
use super::adapter::ManifestReadingNpmAdapter;
use crate::domain::catalogs::interface::CatalogEntriesServicePort;
use crate::domain::packages::interface::ManifestPathsServicePort;
use crate::domain::requirements::interface::RequirementsServicePort;
use crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort;
use ryo_language::Instruments;

/// Bind the npm reader to the linked provider.
#[must_use = "constructs the npm manifest reader"]
pub(crate) fn new<I, P, C, R>(
    instruments: I,
    packages: P,
    catalogs: C,
    requirements: R,
) -> impl ManifestReadingOutboundPort
where
    I: Instruments,
    R: RequirementsServicePort + Send + Sync,
    P: ManifestPathsServicePort + Send + Sync,
    C: CatalogEntriesServicePort + Send + Sync,
{
    ManifestReadingNpmAdapter::new(instruments, packages, catalogs, requirements)
}
