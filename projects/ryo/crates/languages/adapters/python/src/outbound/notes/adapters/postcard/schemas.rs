//! What postcard writes and reads, which the adapter does not control, and its conversion from and into the language's own types: the
//! wire shape of a file's note, written from a view of the note that copies none of its paths, and read into a note of its own.
use super::types::Leftover;
use crate::domain::fact_notes::types::{
    DottedPath, ImportForm, ImportNote, ImportSpelling, Level, Note,
};
use crate::outbound::notes::errors::NotesError;
use ryo_language::Offset;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::Bytes;
use serde::{Deserialize, Serialize};

/// A number, as it is written: how many packages up an import starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct LevelSchema(u32);

/// A place in a file, in bytes, as it is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct OffsetSchema(u32);

/// A text, as it is read.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(super) struct TextSchema(String);

/// What the dotted path of an import names, as it is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum FormSchema {
    /// A module.
    Module,
    /// A module, or a name its last part's module defines.
    Name,
    /// Every name of a module.
    Everything,
}

/// The note of a file, as it is read.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(super) struct NoteSchema {
    /// The imports the file writes, in source order.
    imports: Vec<ImportSchema>,
}

/// One import, as it is read.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(super) struct ImportSchema {
    /// What the path names.
    form: FormSchema,
    /// How many packages up it starts.
    level: LevelSchema,
    /// The path, without its leading dots.
    path: TextSchema,
    /// Where the alias starts.
    start: OffsetSchema,
    /// Where it ends.
    end: OffsetSchema,
    /// The alias as the file writes it, its whitespace left out.
    text: TextSchema,
}

/// The note of a file, as it is written: a view of the note, so that writing it copies none of its paths.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct NoteViewSchema<'a> {
    /// The imports the file writes, in source order.
    imports: Vec<ImportViewSchema<'a>>,
}

/// A borrowed text slice, as it is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub(super) struct TextViewSchema<'a>(&'a str);

/// One import, as it is written.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct ImportViewSchema<'a> {
    /// What the path names.
    form: FormSchema,
    /// How many packages up it starts.
    level: LevelSchema,
    /// The path, without its leading dots.
    path: TextViewSchema<'a>,
    /// Where the alias starts.
    start: OffsetSchema,
    /// Where it ends.
    end: OffsetSchema,
    /// The alias as the file writes it, its whitespace left out.
    text: TextViewSchema<'a>,
}

impl<'a> From<&'a Note> for NoteViewSchema<'a> {
    fn from(note: &'a Note) -> Self {
        Self {
            imports: note
                .imports
                .iter()
                .map(|import| ImportViewSchema {
                    form: match import.form {
                        ImportForm::Module => FormSchema::Module,
                        ImportForm::Name => FormSchema::Name,
                        ImportForm::Everything => FormSchema::Everything,
                    },
                    level: LevelSchema(import.level.0),
                    path: TextViewSchema(&import.path.0),
                    start: OffsetSchema(u32::from(import.start)),
                    end: OffsetSchema(u32::from(import.end)),
                    text: TextViewSchema(&import.text.0),
                })
                .collect(),
        }
    }
}

impl From<NoteSchema> for Note {
    fn from(schema: NoteSchema) -> Self {
        Self {
            imports: schema
                .imports
                .into_iter()
                .map(|import| ImportNote {
                    form: match import.form {
                        FormSchema::Module => ImportForm::Module,
                        FormSchema::Name => ImportForm::Name,
                        FormSchema::Everything => ImportForm::Everything,
                    },
                    level: Level(import.level.0),
                    path: DottedPath(import.path.0.into()),
                    start: Offset::from(import.start.0),
                    end: Offset::from(import.end.0),
                    text: ImportSpelling(import.text.0.into()),
                })
                .collect(),
        }
    }
}

/// Whether `rest`, what postcard left, holds anything.
fn left(rest: ByteSlice<'_>) -> Leftover {
    if <&[u8]>::from(rest).is_empty() {
        Leftover::Nothing
    } else {
        Leftover::More
    }
}

/// Non-empty invalid postcard byte emitted if note serialization fails so decode reports incomplete.
const UNDECODABLE_NOTE_BYTE: u8 = 0xFF;

/// Writes `note` into `out`, in place of what it held.
pub(super) fn write_as(note: &Note, out: &mut Bytes) {
    let mut buffer = Vec::from(std::mem::take(out));
    buffer.clear();
    let encoded = match postcard::to_extend(&NoteViewSchema::from(note), buffer) {
        Ok(written) => written,
        Err(_failed) => vec![UNDECODABLE_NOTE_BYTE],
    };
    *out = Bytes::from(encoded);
}

/// The note `bytes` hold, when they hold exactly one.
pub(super) fn note_from(bytes: ByteSlice<'_>) -> Result<Note, NotesError> {
    let (schema, rest) = postcard::take_from_bytes::<NoteSchema>(<&[u8]>::from(bytes))
        .map_err(|_not_a_note| NotesError::NotANote)?;
    match left(ByteSlice::from(rest)) {
        Leftover::Nothing => Ok(Note::from(schema)),
        Leftover::More => Err(NotesError::NotANote),
    }
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
