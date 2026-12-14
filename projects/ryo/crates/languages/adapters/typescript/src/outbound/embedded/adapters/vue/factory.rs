//! Bind the `vue` adapter to the worker.

/// The adapter that reads the blocks of one single-file component format.
#[must_use = "constructs the Vue embedded script adapter"]
pub(crate) fn new<I>(
    instruments: I,
) -> impl crate::outbound::embedded::interface::EmbeddedOutboundPort
where
    I: ryo_language::Instruments,
{
    super::adapter::EmbeddedVueAdapter::new(instruments)
}
