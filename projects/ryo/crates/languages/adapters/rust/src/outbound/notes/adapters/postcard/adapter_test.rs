//! The `postcard` adapter of the notes port: the port's contract rows run through it, then the cases specific to it: the bytes postcard
//! writes, and what is nothing.

use crate::cases::{Case, CaseName, Expect, Matched, Word, run, selects};
use crate::domain::fact_notes::interface::FactNotes as _;
use crate::domain::fact_notes::service::FactNotesService;

use crate::domain::fact_notes::types::Naming;
use crate::domain::module_tree::types::{
    Body, Cleanliness, EnclosingBlock, ModDeclaration, ModuleFacts, ModuleSegment, ModuleSpelling,
    WrittenPathRef,
};
use crate::domain::paths::types::Section;
use crate::domain::rust_targets::types::WrittenPath;
use crate::outbound::notes::errors::NotesError;
use crate::outbound::notes::fixtures::contract::check;
use crate::outbound::notes::interface::NotesOutboundPort as _;
use ryo_language::{Bytes, Offset};

/// A scenario: what is done with the notes, shown.
type Input = fn() -> Result<String, NotesError>;
/// What it came to.
type Value = &'static str;
type Failure = NotesError;

fn facts() -> ModuleFacts {
    ModuleFacts {
        clean: Cleanliness::Clean,
        declared: vec![
            ModDeclaration {
                gate: crate::domain::module_tree::types::TestGate::Always,
                reach: crate::domain::module_tree::types::Exposure::Dependents,
                around: vec![EnclosingBlock {
                    name: ModuleSegment("outer".into()),
                    path: Section::Present(WrittenPath("x".into())),
                }],
                name: ModuleSegment("leaf".into()),
                body: Body::File,
                path: Section::Absent,
            },
            ModDeclaration {
                gate: crate::domain::module_tree::types::TestGate::Always,
                reach: crate::domain::module_tree::types::Exposure::Dependents,
                around: Vec::new(),
                name: ModuleSegment("inner".into()),
                body: Body::Inline,
                path: Section::Present(WrittenPath("y.rs".into())),
            },
        ],
        written: vec![
            written(&["crate", "a"], &["outer"], (3, 9)),
            written(&["serde", "Serialize"], &[], (11, 300_000)),
            written(&["leaf", "f"], &[], (31, 38)),
        ],
    }
}

fn written(segments: &[&str], enclosing: &[&str], place: (u32, u32)) -> WrittenPathRef {
    WrittenPathRef {
        segments: segments
            .iter()
            .map(|each| ModuleSegment((*each).into()))
            .collect(),
        enclosing: enclosing
            .iter()
            .map(|each| ModuleSegment((*each).into()))
            .collect(),
        start: Offset::from(place.0),
        end: Offset::from(place.1),
        text: ModuleSpelling(segments.join("::").into()),
        bound: None,
        scope: None,
    }
}

fn written_bytes(facts: &ModuleFacts) -> Bytes {
    let mut out = Bytes::default();
    super::factory::new(crate::fixtures::contract::QuietKit).write(
        &FactNotesService::new(crate::fixtures::contract::QuietKit).note_of(facts),
        &mut out,
    );
    out
}

fn read_back() -> Result<String, NotesError> {
    let bytes = written_bytes(&facts());
    let note = super::factory::new(crate::fixtures::contract::QuietKit).note_in(bytes.as_slice());
    note.map(|each| {
        (FactNotesService::new(crate::fixtures::contract::QuietKit)
            .facts_of(&each, &|_| Naming::Known)
            == facts())
        .to_string()
    })
}

fn cut_short() -> Result<String, NotesError> {
    let mut raw = Vec::<u8>::from(written_bytes(&facts()));
    raw.truncate(raw.len().saturating_sub(1));
    super::factory::new(crate::fixtures::contract::QuietKit)
        .note_in(ryo_language::ByteSlice::from(raw.as_slice()))
        .map(|_| String::new())
}

fn trailing() -> Result<String, NotesError> {
    let bytes = written_bytes(&facts());
    let mut raw = Vec::<u8>::from(bytes);
    raw.push(0);
    let extended = Bytes::from(raw);
    super::factory::new(crate::fixtures::contract::QuietKit)
        .note_in(extended.as_slice())
        .map(|_| String::new())
}

fn tiny_bytes() -> String {
    let tiny = ModuleFacts {
        clean: Cleanliness::Clean,
        declared: vec![ModDeclaration {
            gate: crate::domain::module_tree::types::TestGate::Always,
            reach: crate::domain::module_tree::types::Exposure::Dependents,
            around: Vec::new(),
            name: ModuleSegment("a".into()),
            body: Body::File,
            path: Section::Absent,
        }],
        written: Vec::new(),
    };
    format!("{:?}", <&[u8]>::from(written_bytes(&tiny).as_slice()))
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
        expect: Expect::Refusal(|error| selects(Matched(matches!(error, NotesError::NotANote)))),
    },
    Case {
        name: CaseName("a_note_is_written_as_postcard_writes_it"),
        word: Word::Succeeds,
        input: || || Ok(tiny_bytes()),
        expect: Expect::Value("[1, 1, 0, 1, 97, 0, 0, 0, 1, 0]"),
    },
    Case {
        name: CaseName("bytes_followed_by_more_are_no_note"),
        word: Word::Refuses,
        input: || trailing,
        expect: Expect::Refusal(|error| selects(Matched(matches!(error, NotesError::NotANote)))),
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
    let wiring = [Case {
        name: CaseName("factory_uses_the_callers_recorder"),
        word: Word::Succeeds,
        input: || {
            ryo_replay::PointProbe::new(
                "ryo_rust::outbound::notes::adapters::postcard::adapter::NotesPostcardAdapter.write",
            )
        },
        expect: Expect::Value(vec![1, 0, 0]),
    }];
    run(&wiring, Word::Succeeds, |input| {
        Ok::<_, ()>(factory_uses_the_callers_recorder(&input))
    });
}

fn factory_uses_the_callers_recorder(point: &ryo_replay::PointProbe) -> Vec<u8> {
    use crate::domain::fact_notes::types::{Note, NoteFlag};
    let note = Note {
        clean: NoteFlag(true),
        declared: Vec::new(),
        written: Vec::new(),
    };
    let mut bytes = Bytes::from(vec![9; 5]);
    let adapter = super::factory::new(point.worker());
    point
        .verify_once(|| adapter.write(&note, &mut bytes))
        .expect("one measured write");
    let read = ryo_replay::PointProbe::new(
        "ryo_rust::outbound::notes::adapters::postcard::adapter::NotesPostcardAdapter.note_in",
    );
    let decoder = super::factory::new(read.worker());
    let answer = read
        .verify_once(|| decoder.note_in(bytes.as_slice()))
        .expect("one measured read");
    assert_eq!(answer, Ok(note));
    <&[u8]>::from(bytes.as_slice()).to_vec()
}
