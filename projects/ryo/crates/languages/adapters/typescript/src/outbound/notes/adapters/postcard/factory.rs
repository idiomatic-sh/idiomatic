//! Bind the `postcard` adapter to the worker.

/// The `postcard` notes adapter.
#[must_use = "constructs the postcard notes adapter"]
pub(crate) fn new<I>(instruments: I) -> impl crate::outbound::notes::interface::NotesOutboundPort
where
    I: ryo_language::Instruments,
{
    super::adapter::NotesPostcardAdapter::new(instruments)
}
