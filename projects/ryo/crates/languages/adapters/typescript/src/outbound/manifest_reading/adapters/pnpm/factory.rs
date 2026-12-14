//! Bind the `pnpm` adapter to the worker.

/// Bind the pnpm reader to the linked provider.
#[must_use = "constructs the pnpm manifest reader"]
pub(crate) fn new<I, P, C>(
    instruments: I,
    packages: P,
    catalogs: C,
) -> impl crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort
where
    I: ryo_language::Instruments,
    P: crate::domain::packages::interface::ManifestPathsServicePort + Send + Sync,
    C: crate::domain::catalogs::interface::CatalogEntries + Send + Sync,
{
    super::adapter::ManifestReadingPnpmAdapter::new(instruments, packages, catalogs)
}
