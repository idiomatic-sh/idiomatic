//! The `postcard` adapter of the notes port: the port's contract rows run through it, then the cases specific to it: the bytes postcard
//! writes, and what is nothing.

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::fact_notes::types::{ImportNote, ImportPath, ImportSpelling, Note};
use crate::outbound::notes::errors::NotesError;
use crate::outbound::notes::fixtures::contract::check;
use crate::outbound::notes::interface::NotesOutboundPort as _;
use ryo_language::{Bytes, Offset};

/// A scenario: what is done with the notes, shown.
type Input = fn() -> Result<String, NotesError>;
/// What it came to.
type Value = &'static str;
type Failure = NotesError;

fn note() -> Note {
    Note {
        imports: vec![
            ImportNote {
                path: ImportPath("example.com/a b".into()),
                start: Offset::from(3_u32),
                end: Offset::from(9_u32),
                text: ImportSpelling("\"example.com/a\"".into()),
            },
            ImportNote {
                path: ImportPath("fmt".into()),
                start: Offset::from(11_u32),
                end: Offset::from(300_000_u32),
                text: ImportSpelling("\"fmt\"".into()),
            },
        ],
    }
}

fn written_bytes(note: &Note) -> Bytes {
    let mut out = Bytes::from(vec![9, 9, 9]);
    super::factory::new(crate::fixtures::contract::QuietKit).write(note, &mut out);
    out
}

fn read_back() -> Result<String, NotesError> {
    let bytes = written_bytes(&note());
    super::factory::new(crate::fixtures::contract::QuietKit)
        .note_in(bytes.as_slice())
        .map(|each| (each == note()).to_string())
}

fn cut_short() -> Result<String, NotesError> {
    let bytes = written_bytes(&note());
    let raw: &[u8] = bytes.as_slice().into();
    super::factory::new(crate::fixtures::contract::QuietKit)
        .note_in(ryo_language::ByteSlice::from(&raw[..raw.len() - 1]))
        .map(|_| String::new())
}

fn trailing() -> Result<String, NotesError> {
    let mut raw = <&[u8]>::from(written_bytes(&note()).as_slice()).to_vec();
    raw.push(0);
    super::factory::new(crate::fixtures::contract::QuietKit)
        .note_in(ryo_language::ByteSlice::from(raw.as_slice()))
        .map(|_| String::new())
}

fn tiny_bytes() -> String {
    let tiny = Note {
        imports: vec![ImportNote {
            path: ImportPath("a".into()),
            start: Offset::from(1_u32),
            end: Offset::from(2_u32),
            text: ImportSpelling("a".into()),
        }],
    };
    format!("{:?}", <&[u8]>::from(written_bytes(&tiny).as_slice()))
}

fn no_import_bytes() -> String {
    format!(
        "{:?}",
        <&[u8]>::from(written_bytes(&Note::default()).as_slice())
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
        name: CaseName("a_note_is_written_as_postcard_writes_it"),
        word: Word::Succeeds,
        input: || || Ok(tiny_bytes()),
        expect: Expect::Value("[1, 1, 97, 1, 2, 1, 97]"),
    },
    Case {
        name: CaseName("a_file_with_no_import_is_noted_as_an_empty_list"),
        word: Word::Succeeds,
        input: || || Ok(no_import_bytes()),
        expect: Expect::Value("[0]"),
    },
    Case {
        name: CaseName("bytes_cut_short_are_no_note"),
        word: Word::Refuses,
        input: || cut_short,
        expect: Expect::Error(NotesError::NotANote),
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
    check(&super::factory::new(crate::fixtures::contract::QuietKit));
    run(CASES, Word::Succeeds, |input| input().map(subject));
    run(CASES, Word::Refuses, |input| input().map(subject));
}
