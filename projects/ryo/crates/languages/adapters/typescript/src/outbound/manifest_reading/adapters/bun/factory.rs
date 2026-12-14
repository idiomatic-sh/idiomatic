//! Bind the `bun` adapter to the worker.

/// Bind the bun reader to the linked provider.
#[must_use = "constructs the bun manifest reader"]
pub(crate) fn new<I, C>(
    instruments: I,
    catalogs: C,
) -> impl crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort
where
    I: ryo_language::Instruments,
    C: crate::domain::catalogs::interface::CatalogEntries + Send + Sync,
{
    super::adapter::ManifestReadingBunAdapter::new(instruments, catalogs)
}
