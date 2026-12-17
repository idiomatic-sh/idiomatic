//! The notes port, implemented with `postcard`: a note is written as postcard writes its wire shape, and bytes that are not exactly one
//! such shape, cut short or followed by more, are nothing. The library's names stop in `schemas.rs`, with the shapes.
use super::schemas;
use crate::domain::fact_notes::types::Note;
use crate::outbound::notes::errors::NotesError;
use crate::outbound::notes::interface::NotesOutboundPort;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::Bytes;

/// The `postcard` notes adapter.
#[derive(Debug)]
pub(super) struct NotesPostcardAdapter<I> {
    /// Instruments selected by the linked provider.
    instruments: I,
}

impl<I> NotesPostcardAdapter<I>
where
    I: Instruments,
{
    /// Bind this adapter to the worker recorder.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> NotesOutboundPort for NotesPostcardAdapter<I> {
    fn write(&self, note: &Note, out: &mut Bytes) {
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(NotesPostcardAdapter.write)
        )));
        schemas::write_as(note, out);
        self.instruments.leave(start, &[]);
    }

    fn note_in(&self, bytes: ByteSlice<'_>) -> Result<Note, NotesError> {
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(NotesPostcardAdapter.note_in)
        )));
        let result = schemas::note_from(bytes);
        self.instruments.leave(start, &[]);
        result
    }
}
