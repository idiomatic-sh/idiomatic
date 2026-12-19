//! Bind the `vue` adapter to the worker.
use super::adapter::EmbeddedVueAdapter;
use crate::outbound::embedded::interface::EmbeddedOutboundPort;
use ryo_language::Instruments;

/// The adapter that reads the blocks of one single-file component format.
#[must_use = "constructs the Vue embedded script adapter"]
pub(crate) fn new<I>(instruments: I) -> impl EmbeddedOutboundPort
where
    I: Instruments,
{
    EmbeddedVueAdapter::new(instruments)
}
