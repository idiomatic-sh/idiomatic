//! Check `prose` through the worker's production reader.
use super::super::fixtures::contract;
use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::reading;
use ryo_language::{Prose, Relation, RelationsItem as _};
use ryo_replay::PointProbe;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("prose_matches_the_typed_fixture"),
        word: Word::Succeeds,
        input: || {
            Source::fixture(
                Relation::Prose,
                "prose/input.md",
                include_bytes!("../../../../../../tests/fixtures/relations/prose/input.md"),
            )
        },
        expect: Expect::Value(11),
    },
    Case {
        name: CaseName("empty_document_has_no_prose"),
        word: Word::Succeeds,
        input: || Source::sample(b"", Vec::new()),
        expect: Expect::Value(0),
    },
];

/// Run the typed reader against the case's full reference.
fn subject(source: Input) -> Value {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::prose::item::",
        stringify!(ProseItem),
        ".fill"
    ));
    let reader = reading::new(point.worker(), point.storage());
    contract::check_with(source, Prose::kinds(), |path, source| {
        point
            .verify_once(|| reader.read_at::<Prose>(path, source))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
