//! Bind the `svelte` adapter to the worker.
use super::adapter::EmbeddedSvelteAdapter;
use crate::outbound::embedded::interface::EmbeddedOutboundPort;
use ryo_language::Instruments;

/// The adapter that reads the blocks of another single-file component format.
#[must_use = "constructs the Svelte embedded script adapter"]
pub(crate) fn new<I>(instruments: I) -> impl EmbeddedOutboundPort
where
    I: Instruments,
{
    EmbeddedSvelteAdapter::new(instruments)
}
