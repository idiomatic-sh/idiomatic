//! Bind the `pnpm` adapter to the worker.
use super::adapter::ManifestReadingPnpmAdapter;
use crate::domain::catalogs::interface::CatalogEntriesServicePort;
use crate::domain::packages::interface::ManifestPathsServicePort;
use crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort;
use ryo_language::Instruments;

/// Bind the pnpm reader to the linked provider.
#[must_use = "constructs the pnpm manifest reader"]
pub(crate) fn new<I, P, C>(
    instruments: I,
    packages: P,
    catalogs: C,
) -> impl ManifestReadingOutboundPort
where
    I: Instruments,
    P: ManifestPathsServicePort + Send + Sync,
    C: CatalogEntriesServicePort + Send + Sync,
{
    ManifestReadingPnpmAdapter::new(instruments, packages, catalogs)
}
