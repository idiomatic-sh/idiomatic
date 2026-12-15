//! Check `string_literal` through the worker's production reader.
use super::super::fixtures::contract;
use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::reading;
use ryo_language::{Relation, RelationsItem as _, StringLiteral};
use ryo_replay::PointProbe;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("string_literal_matches_the_typed_fixture"),
        word: Word::Succeeds,
        input: || {
            Source::fixture(
                Relation::StringLiteral,
                "string_literal/input.md",
                include_bytes!(
                    "../../../../../../tests/fixtures/relations/string_literal/input.md"
                ),
            )
        },
        expect: Expect::Value(3),
    },
    Case {
        name: CaseName("plain_text_has_no_code_literal"),
        word: Word::Succeeds,
        input: || Source::sample(b"hello", Vec::new()),
        expect: Expect::Value(0),
    },
];

/// Run the typed reader against the case's full reference.
fn subject(source: Input) -> Value {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::string_literal::item::",
        stringify!(StringLiteralItem),
        ".fill"
    ));
    let reader = reading::new(point.worker(), point.storage());
    contract::check_with(source, StringLiteral::kinds(), |path, source| {
        point
            .verify_once(|| reader.read_at::<StringLiteral>(path, source))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
