//! Bind the `bun` adapter to the worker.
use super::adapter::ManifestReadingBunAdapter;
use crate::domain::catalogs::interface::CatalogEntriesServicePort;
use crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort;
use ryo_language::Instruments;

/// Bind the bun reader to the linked provider.
#[must_use = "constructs the bun manifest reader"]
pub(crate) fn new<I, C>(instruments: I, catalogs: C) -> impl ManifestReadingOutboundPort
where
    I: Instruments,
    C: CatalogEntriesServicePort + Send + Sync,
{
    ManifestReadingBunAdapter::new(instruments, catalogs)
}
