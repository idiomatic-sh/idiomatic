//! Check `defines` through the worker's production reader.
use super::super::fixtures::contract;
use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::reading;
use ryo_language::Defines;
use ryo_language::RelationsItem as _;
use ryo_replay::PointProbe;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("defines_matches_the_typed_fixture"),
        word: Word::Succeeds,
        input: || {
            Source::fixture(
                "defines/input.html",
                include_bytes!("../../../../../../tests/fixtures/relations/defines/input.html"),
            )
        },
        expect: Expect::Value(3),
    },
    Case {
        name: CaseName("paragraph_without_an_id_has_no_definition"),
        word: Word::Succeeds,
        input: || Source::sample(b"<p>text</p>", Vec::new()),
        expect: Expect::Value(0),
    },
];

/// Run the typed reader against the case's full reference.
fn subject(source: Input) -> Value {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::defines::item::",
        stringify!(DefinesItem),
        ".fill"
    ));
    let reader = reading::new(point.worker(), point.storage());
    contract::check_with(source, Defines::KINDS, |path, source| {
        point
            .verify_once(|| reader.read_at::<Defines>(path, source))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
