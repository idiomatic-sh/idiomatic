//! Check `static_import` through the worker's production reader.

use super::super::fixtures::contract::{Source, check_with};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::reading::read_at;
use ryo_language::{RelationsItem as _, StaticImport};

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("static_import_matches_the_typed_fixture"),
        word: Word::Succeeds,
        input: || {
            Source::fixture(
                "static_import/input.css",
                include_bytes!(
                    "../../../../../../tests/fixtures/relations/static_import/input.css"
                ),
            )
        },
        expect: Expect::Value(2),
    },
    Case {
        name: CaseName("a_url_in_a_rule_is_not_an_import"),
        word: Word::Succeeds,
        input: || Source::sample(b"a{background:url(file.png)}", Vec::new()),
        expect: Expect::Value(0),
    },
];

/// Run the typed reader against the case's full reference.
fn subject(source: Input) -> Value {
    check_with(source, StaticImport::kinds(), read_at::<StaticImport>)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
