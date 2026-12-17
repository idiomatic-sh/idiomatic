//! The fake of the `notes` port: what the language's tests stand in for it with.

use super::super::errors::NotesError;
use super::super::interface::NotesOutboundPort;
use crate::domain::fact_notes::types::Note;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::Bytes;

/// What the language's tests stand in for `notes` with: it writes one byte for anything and reads nothing back.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct NotesFake;

impl NotesOutboundPort for NotesFake {
    fn write(&self, _note: &Note<'_>, out: &mut Bytes) {
        *out = Bytes::from(vec![1_u8]);
    }

    fn note_in<'a>(&self, _bytes: ByteSlice<'a>) -> Result<Note<'a>, NotesError> {
        Err(NotesError::NotANote)
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
