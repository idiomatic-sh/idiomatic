//! The `postcard` adapter of the `notes` port: the port's contract and what is specific to postcard's wire format.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::fact_notes::types::{ImportNote, ImportSpelling, Note, Specifier};
use crate::fixtures::contract::QuietKit;
use crate::outbound::notes::errors::NotesError;
use crate::outbound::notes::interface::NotesOutboundPort as _;
use ryo_language::Offset;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::Bytes;

/// A scenario: what is written and read, and what it comes to.
type Input = fn() -> Result<String, NotesError>;
/// What it came to.
type Value = &'static str;
type Failure = NotesError;

fn note() -> Note {
    Note {
        imports: vec![
            ImportNote {
                specifier: Specifier("./a".into()),
                start: Offset::from(0_u32),
                end: Offset::from(10_u32),
                text: ImportSpelling("import'./a'".into()),
            },
            ImportNote {
                specifier: Specifier("pkg/b".into()),
                start: Offset::from(11_u32),
                end: Offset::from(24_u32),
                text: ImportSpelling("import'pkg/b'".into()),
            },
        ],
    }
}

fn written_bytes(note: &Note) -> Bytes {
    let mut out = Bytes::from(vec![9, 9, 9]);
    super::factory::new(QuietKit).write(note, &mut out);
    out
}

fn read_back() -> Result<String, NotesError> {
    let bytes = written_bytes(&note());
    super::factory::new(QuietKit)
        .note_in(ByteSlice::from(&bytes))
        .map(|each| (each == note()).to_string())
}

fn cut_short() -> Result<String, NotesError> {
    let bytes = written_bytes(&note());
    let slice = <&[u8]>::from(ByteSlice::from(&bytes));
    super::factory::new(QuietKit)
        .note_in(ByteSlice::from(&slice[..slice.len() - 1]))
        .map(|_| String::new())
}

fn trailing() -> Result<String, NotesError> {
    let mut raw = Vec::from(written_bytes(&note()));
    raw.push(0);
    super::factory::new(QuietKit)
        .note_in(ByteSlice::from(raw.as_slice()))
        .map(|_| String::new())
}

fn tiny_bytes() -> String {
    let tiny = Note {
        imports: vec![ImportNote {
            specifier: Specifier("a".into()),
            start: Offset::from(1_u32),
            end: Offset::from(2_u32),
            text: ImportSpelling("a".into()),
        }],
    };
    format!(
        "{:?}",
        <&[u8]>::from(ByteSlice::from(&written_bytes(&tiny)))
    )
}

fn no_import_bytes() -> String {
    format!(
        "{:?}",
        <&[u8]>::from(ByteSlice::from(&written_bytes(&Note::default())))
    )
}

/// The rows of what is specific to this adapter.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("notes_are_read_back_as_they_were_written"),
        word: Word::Succeeds,
        input: || read_back,
        expect: Expect::Value("true"),
    },
    Case {
        name: CaseName("bytes_cut_short_are_no_note"),
        word: Word::Refuses,
        input: || cut_short,
        expect: Expect::Error(NotesError::NotANote),
    },
    Case {
        name: CaseName("a_note_is_written_as_postcard_writes_it"),
        word: Word::Succeeds,
        input: || || Ok(tiny_bytes()),
        expect: Expect::Value("[1, 1, 97, 1, 2, 1, 97]"),
    },
    Case {
        name: CaseName("a_note_of_no_import_is_an_empty_list"),
        word: Word::Succeeds,
        input: || || Ok(no_import_bytes()),
        expect: Expect::Value("[0]"),
    },
    Case {
        name: CaseName("bytes_followed_by_more_are_no_note"),
        word: Word::Refuses,
        input: || trailing,
        expect: Expect::Error(NotesError::NotANote),
    },
];

fn subject(shown: String) -> Value {
    // The answer is leaked: a case compares it with text that lives for the whole run.
    Box::leak(shown.into_boxed_str())
}

#[test]
fn succeeds() {
    crate::outbound::notes::fixtures::contract::check(&super::factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, |input| input().map(subject));
    cases::run(CASES, Word::Refuses, |input| input().map(subject));
}
