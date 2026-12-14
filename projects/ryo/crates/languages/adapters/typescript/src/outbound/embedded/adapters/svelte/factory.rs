//! Bind the `svelte` adapter to the worker.

/// The adapter that reads the blocks of another single-file component format.
#[must_use = "constructs the Svelte embedded script adapter"]
pub(crate) fn new<I>(
    instruments: I,
) -> impl crate::outbound::embedded::interface::EmbeddedOutboundPort
where
    I: ryo_language::Instruments,
{
    super::adapter::EmbeddedSvelteAdapter::new(instruments)
}
