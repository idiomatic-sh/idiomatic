//! Construct the notes adapter for one worker.
use super::adapter::NotesPostcardAdapter;
use crate::outbound::notes::interface::NotesOutboundPort;
use ryo_language::Instruments;

/// Bind the worker's instruments.
pub(crate) fn new<I>(instruments: I) -> impl NotesOutboundPort
where
    I: Instruments,
{
    NotesPostcardAdapter::new(instruments)
}
