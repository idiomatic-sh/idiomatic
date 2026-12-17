//! Check `sequence_element` through the worker's production reader.
use super::super::fixtures::contract;
use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::reading;
use ryo_language::RelationsItem as _;
use ryo_language::SequenceElement;
use ryo_replay::PointProbe;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("sequence_element_matches_the_typed_fixture"),
        word: Word::Succeeds,
        input: || {
            Source::fixture(
                "sequence_element/input.toml",
                include_bytes!(
                    "../../../../../../tests/fixtures/relations/sequence_element/input.toml"
                ),
            )
        },
        expect: Expect::Value(14),
    },
    Case {
        name: CaseName("empty_array_has_no_elements"),
        word: Word::Succeeds,
        input: || Source::sample(b"a = []", Vec::new()),
        expect: Expect::Value(0),
    },
];

/// Run the typed reader against the case's full reference.
fn subject(source: Input) -> Value {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::sequence_element::item::",
        stringify!(SequenceElementItem),
        ".fill"
    ));
    let reader = reading::new(point.worker(), point.storage());
    contract::check_with(source, SequenceElement::KINDS, |path, source| {
        point
            .verify_once(|| reader.read_at::<SequenceElement>(path, source))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
