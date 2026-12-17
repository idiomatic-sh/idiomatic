//! Check `reference` through the worker's production reader.
use super::super::fixtures::contract;
use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::reading;
use ryo_language::Reference;
use ryo_language::RelationsItem as _;
use ryo_replay::PointProbe;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("reference_matches_the_typed_fixture"),
        word: Word::Succeeds,
        input: || {
            Source::fixture(
                "reference/input.html",
                include_bytes!("../../../../../../tests/fixtures/relations/reference/input.html"),
            )
        },
        expect: Expect::Value(7),
    },
    Case {
        name: CaseName("plain_text_is_not_a_link"),
        word: Word::Succeeds,
        input: || Source::sample(b"<p>text</p>", Vec::new()),
        expect: Expect::Value(0),
    },
];

/// Run the typed reader against the case's full reference.
fn subject(source: Input) -> Value {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::reference::item::",
        stringify!(ReferenceItem),
        ".fill"
    ));
    let reader = reading::new(point.worker(), point.storage());
    contract::check_with(source, Reference::KINDS, |path, source| {
        point
            .verify_once(|| reader.read_at::<Reference>(path, source))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
