//! The schemas' cases: what is converted into the wire shapes comes back as it was,
//! and corrupted bytes are refused as `NotesError::NotANote`.
use super::{
    FormSchema, ImportSchema, LevelSchema, NoteSchema, NoteViewSchema, OffsetSchema, TextSchema,
};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::fact_notes::types::{
    DottedPath, ImportForm, ImportNote, ImportSpelling, Level, Note,
};
use crate::fixtures::contract::QuietKit;
use crate::outbound::notes::errors::NotesError;
use crate::outbound::notes::interface::NotesOutboundPort as _;
use ryo_language::Offset;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::Bytes;

/// A scenario: either a valid wire-shape check or a corrupted-bytes refusal check.
#[derive(Clone, Copy, Debug)]
enum Ask {
    /// Round-tripping `NoteSchema` into `Note`.
    RoundTrip,
    /// Constructing `NoteViewSchema` from `&Note`.
    View,
    /// Decoding corrupted postcard bytes through `NotesPostcardAdapter`.
    Corrupted,
}

type Input = Ask;
/// What the scenario produced.
type Value = &'static str;
type Failure = NotesError;

fn note() -> Note {
    Note {
        imports: vec![ImportNote {
            form: ImportForm::Name,
            level: Level(2),
            path: DottedPath("a.b".into()),
            start: Offset::from(3),
            end: Offset::from(9),
            text: ImportSpelling("b".into()),
        }],
    }
}

fn note_is_read_as_it_is_written() -> String {
    let schema = NoteSchema {
        imports: vec![ImportSchema {
            form: FormSchema::Name,
            level: LevelSchema(2),
            path: TextSchema("a.b".into()),
            start: OffsetSchema(3),
            end: OffsetSchema(9),
            text: TextSchema("b".into()),
        }],
    };
    (Note::from(schema) == note()).to_string()
}

fn view_holds_the_note() -> String {
    let note = note();
    let view = NoteViewSchema::from(&note);
    format!("{view:?}")
}

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_note_is_read_from_its_wire_shape_as_it_was_written"),
        word: Word::Succeeds,
        input: || Ask::RoundTrip,
        expect: Expect::Value("true"),
    },
    Case {
        name: CaseName("a_note_is_written_from_a_view_of_it"),
        word: Word::Succeeds,
        input: || Ask::View,
        expect: Expect::Value(
            "NoteViewSchema { imports: [ImportViewSchema { form: Name, level: LevelSchema(2), path: TextViewSchema(\"a.b\"), start: OffsetSchema(3), end: OffsetSchema(9), text: TextViewSchema(\"b\") }] }",
        ),
    },
    Case {
        name: CaseName("corrupted_bytes_return_not_a_note"),
        word: Word::Refuses,
        input: || Ask::Corrupted,
        expect: Expect::Error(NotesError::NotANote),
    },
];

fn subject(asked: Input) -> Result<Value, Failure> {
    match asked {
        Ask::RoundTrip => Ok(Box::leak(note_is_read_as_it_is_written().into_boxed_str())),
        Ask::View => Ok(Box::leak(view_holds_the_note().into_boxed_str())),
        Ask::Corrupted => {
            let adapter = super::super::factory::new(QuietKit);
            let bad = Bytes::from(vec![0xff_u8, 0xfe_u8, 0xfd_u8]);
            let _decoded = adapter.note_in(ByteSlice::from(&bad))?;
            Ok("decoded")
        }
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}
