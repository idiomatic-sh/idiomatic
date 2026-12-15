//! Bind the `tsconfig` adapter to the worker.
use super::adapter::ManifestReadingTsconfigAdapter;
use crate::domain::packages::interface::ManifestPathsServicePort;
use crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort;
use ryo_language::Instruments;

/// Bind the tsconfig reader to the linked provider.
#[must_use = "constructs the tsconfig manifest reader"]
pub(crate) fn new<I, P>(instruments: I, packages: P) -> impl ManifestReadingOutboundPort
where
    I: Instruments,
    P: ManifestPathsServicePort + Send + Sync,
{
    ManifestReadingTsconfigAdapter::new(instruments, packages)
}
