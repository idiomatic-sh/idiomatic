//! Bind the `npm` adapter to the worker.

/// Bind the npm reader to the linked provider.
#[must_use = "constructs the npm manifest reader"]
pub(crate) fn new<I, P, C, R>(
    instruments: I,
    packages: P,
    catalogs: C,
    requirements: R,
) -> impl crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort
where
    I: ryo_language::Instruments,
    R: crate::domain::catalogs::interface::ReadRequirements + Send + Sync,
    P: crate::domain::packages::interface::ManifestPathsServicePort + Send + Sync,
    C: crate::domain::catalogs::interface::CatalogEntries + Send + Sync,
{
    super::adapter::ManifestReadingNpmAdapter::new(instruments, packages, catalogs, requirements)
}
