//! Bind the `tsconfig` adapter to the worker.

/// Bind the tsconfig reader to the linked provider.
#[must_use = "constructs the tsconfig manifest reader"]
pub(crate) fn new<I, P>(
    instruments: I,
    packages: P,
) -> impl crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort
where
    I: ryo_language::Instruments,
    P: crate::domain::packages::interface::ManifestPathsServicePort + Send + Sync,
{
    super::adapter::ManifestReadingTsconfigAdapter::new(instruments, packages)
}
