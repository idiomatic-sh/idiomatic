//! Check `string_literal` through the worker's production reader.

use super::super::fixtures::contract::{Source, check_with};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::reading::read_at;
use ryo_language::{RelationsItem as _, StringLiteral};

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("string_literal_matches_the_typed_fixture"),
        word: Word::Succeeds,
        input: || {
            Source::fixture(
                "string_literal/input.json",
                include_bytes!(
                    "../../../../../../tests/fixtures/relations/string_literal/input.json"
                ),
            )
        },
        expect: Expect::Value(3),
    },
    Case {
        name: CaseName("member_keys_are_not_string_values"),
        word: Word::Succeeds,
        input: || Source::sample(b"{\"k\":1}", Vec::new()),
        expect: Expect::Value(0),
    },
];

/// Run the typed reader against the case's full reference.
fn subject(source: Input) -> Value {
    check_with(source, StringLiteral::kinds(), read_at::<StringLiteral>)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
