//! Bind the `postcard` adapter to the worker.
use super::adapter::NotesPostcardAdapter;
use crate::outbound::notes::interface::NotesOutboundPort;
use ryo_language::Instruments;

/// The `postcard` notes adapter.
#[must_use = "constructs the postcard notes adapter"]
pub(crate) fn new<I>(instruments: I) -> impl NotesOutboundPort
where
    I: Instruments,
{
    NotesPostcardAdapter::new(instruments)
}
