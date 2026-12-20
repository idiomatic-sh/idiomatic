//! The `fact_notes` service's cases, on values alone: the bytes the notes are written as are the port's.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::fact_notes::interface::FactNotesServicePort;
use crate::domain::module_tree::types::{
    Body, Cleanliness, EnclosingBlock, ModDeclaration, ModuleFacts, ModuleSegment,
    ModuleSegmentSet, ModuleSpelling, WrittenPathRef,
};
use crate::domain::paths::types::Section;
use crate::domain::rust_targets::types::WrittenPath;
use crate::fixtures::contract::QuietKit;
use ryo_language::Offset;
use ryo_replay::PointProbe;
use std::collections::BTreeSet;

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
    let notes = crate::domain::fact_notes::factory::new(QuietKit);
    (notes.facts_of(
        &notes.note_of(&facts()),
        &ModuleSegmentSet(BTreeSet::from([
            ModuleSegment("serde".into()),
            ModuleSegment("leaf".into()),
        ])),
    ) == facts())
    .to_string()
}

fn unnamed_paths() -> String {
    let notes = crate::domain::fact_notes::factory::new(QuietKit);
    let kept = notes.facts_of(
        &notes.note_of(&facts()),
        &ModuleSegmentSet(BTreeSet::from([ModuleSegment("leaf".into())])),
    );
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

/// Check a single measured call with no matching project names.
fn check(service: &impl FactNotesServicePort) {
    let original = facts();
    let note = service.note_of(&original);
    let result = service.facts_of(&note, &ModuleSegmentSet::default());
    assert_eq!(result.declared, original.declared);
    assert_eq!(result.written, original.written[..1]);
}
#[test]
fn succeeds() {
    let name = "ryo_rust::domain::fact_notes::service::FactNotesService.facts_of";
    let probe = PointProbe::new(name);
    let service = super::factory::new(probe.worker().at_point(name));
    probe
        .verify_once(|| check(&service))
        .expect("one measured project read");
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
