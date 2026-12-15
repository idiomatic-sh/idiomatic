//! Construct the notes adapter for one worker.

use crate::outbound::notes::interface::NotesOutboundPort;

/// Bind the worker's instruments.
pub(crate) fn new<I>(instruments: I) -> impl NotesOutboundPort
where
    I: ryo_language::Instruments,
{
    super::adapter::NotesPostcardAdapter::new(instruments)
}
