//! The notes port, implemented with `postcard`: a note is written as postcard writes its wire shape, and bytes that are not exactly one
//! such shape, cut short or followed by more, are nothing. The library's names stop in `schemas.rs`, with the shapes.

use super::schemas::{note_from, write_as};
use crate::domain::fact_notes::types::Note;
use crate::outbound::notes::errors::NotesError;
use crate::outbound::notes::interface::NotesOutboundPort;
use ryo_language::{ByteSlice, Bytes, Instruments};

/// The `postcard` notes adapter.
#[derive(Debug)]
pub(super) struct NotesPostcardAdapter<I> {
    /// Instruments selected by the linked provider.
    kit: I,
}

impl<I: Instruments> NotesPostcardAdapter<I> {
    /// Bind the caller's measuring kit.
    pub(super) const fn new(kit: I) -> Self {
        Self { kit }
    }
}

impl<I: Instruments> NotesOutboundPort for NotesPostcardAdapter<I> {
    fn write(&self, note: &Note<'_>, out: &mut Bytes) {
        let start = self.kit.enter(ryo_language::PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(NotesPostcardAdapter.write)
        )));
        write_as(note, out);
        self.kit.leave(start, &[]);
    }

    fn note_in<'a>(&self, bytes: ByteSlice<'a>) -> Result<Note<'a>, NotesError> {
        let start = self.kit.enter(ryo_language::PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(NotesPostcardAdapter.note_in)
        )));
        let result = note_from(bytes);
        self.kit.leave(start, &[]);
        result
    }
}
