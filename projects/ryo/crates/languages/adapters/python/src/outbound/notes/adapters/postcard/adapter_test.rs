//! Exercise the notes contract and the exact postcard framing of a single import.
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::fact_notes::types::{
    DottedPath, ImportForm, ImportNote, ImportSpelling, Level, Note,
};
use crate::fixtures::contract::QuietKit;
use crate::outbound::notes::errors::NotesError;
use crate::outbound::notes::interface::NotesOutboundPort as _;
use crate::{cases, selects};
use ryo_language::Offset;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::Bytes;

type Input = &'static [u8];
type Value = usize;
type Failure = NotesError;

// One relative name from level two, path a.b, offsets 3 to 9 and spelling b.
const ONE_IMPORT: &[u8] = &[1, 1, 2, 3, b'a', b'.', b'b', 3, 9, 1, b'b'];

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("an_empty_note_has_no_imports"),
        word: Word::Succeeds,
        input: || &[0],
        expect: Expect::Value(0),
    },
    Case {
        name: CaseName("bytes_after_a_complete_note_are_refused"),
        word: Word::Refuses,
        input: || &[0, 1],
        expect: Expect::PythonManifestRefusal(|error| selects!(error, NotesError::NotANote)),
    },
    Case {
        name: CaseName("truncated_import_spelling_is_refused"),
        word: Word::Refuses,
        input: || &ONE_IMPORT[..ONE_IMPORT.len() - 1],
        expect: Expect::PythonManifestRefusal(|error| selects!(error, NotesError::NotANote)),
    },
];

fn subject(input: Input) -> Result<Value, Failure> {
    let adapter = super::factory::new(QuietKit);
    let note = adapter.note_in(ByteSlice::from(input))?;
    Ok(note.imports.len())
}

#[test]
fn succeeds() {
    let adapter = super::factory::new(QuietKit);
    crate::outbound::notes::fixtures::contract::check(&adapter);
    let note = Note {
        imports: vec![ImportNote {
            form: ImportForm::Name,
            level: Level(2),
            path: DottedPath("a.b".into()),
            start: Offset::from(3),
            end: Offset::from(9),
            text: ImportSpelling("b".into()),
        }],
    };
    let mut bytes = Bytes::from(vec![9, 9]);
    adapter.write(&note, &mut bytes);
    assert_eq!(<&[u8]>::from(ByteSlice::from(&bytes)), ONE_IMPORT);
    assert_eq!(adapter.note_in(ByteSlice::from(ONE_IMPORT)), Ok(note));
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}
