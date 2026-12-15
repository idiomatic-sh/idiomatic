//! The `fact_notes` service's cases, on values alone: the bytes the notes are written as are the port's.
use super::types::Naming;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::fact_notes::interface::FactNotes as _;
use crate::domain::fact_notes::service::FactNotesService;
use crate::domain::module_tree::types::{
    Body, Cleanliness, EnclosingBlock, ModDeclaration, ModuleFacts, ModuleSegment, ModuleSpelling,
    WrittenPathRef,
};
use crate::domain::paths::types::Section;
use crate::domain::rust_targets::types::WrittenPath;
use crate::fixtures::contract::QuietKit;
use ryo_language::Offset;

/// A scenario: what is asked of the notes of the facts, shown.
type Input = fn() -> String;
/// What it came to.
type Value = &'static str;
type Failure = ();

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

fn read_back() -> String {
    let notes = FactNotesService::new(QuietKit);
    (notes.facts_of(&notes.note_of(&facts()), &|_| Naming::Known) == facts()).to_string()
}

fn unnamed_paths() -> String {
    let notes = FactNotesService::new(QuietKit);
    let kept = notes.facts_of(&notes.note_of(&facts()), &|first| {
        if &**first == "leaf" {
            Naming::Known
        } else {
            Naming::Unknown
        }
    });
    let first: Vec<&str> = kept.written.iter().map(|each| &*each.segments[0]).collect();
    format!("{} {}", first.join(" "), kept.declared == facts().declared)
}

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("facts_are_read_back_from_their_notes"),
        word: Word::Succeeds,
        input: || read_back,
        expect: Expect::Value("true"),
    },
    Case {
        name: CaseName("a_path_that_names_nothing_of_the_repository_is_left_out"),
        word: Word::Succeeds,
        input: || unnamed_paths,
        expect: Expect::Value("crate leaf true"),
    },
];

fn subject(scenario: Input) -> Value {
    // The answer is leaked: a case compares it with text that lives for the whole run.
    Box::leak(scenario().into_boxed_str())
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
