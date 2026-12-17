//! Check `syntax_error` through the worker's production reader.
use super::super::fixtures::contract;
use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::reading;
use ryo_language::RelationsItem as _;
use ryo_language::SyntaxError;
use ryo_replay::PointProbe;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("syntax_error_matches_the_typed_fixture"),
        word: Word::Succeeds,
        input: || {
            Source::fixture(
                "syntax_error/input.toml",
                include_bytes!(
                    "../../../../../../tests/fixtures/relations/syntax_error/input.toml"
                ),
            )
        },
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("empty_table_is_well_formed"),
        word: Word::Succeeds,
        input: || Source::sample(b"[table]\n", Vec::new()),
        expect: Expect::Value(0),
    },
];

/// Run the typed reader against the case's full reference.
fn subject(source: Input) -> Value {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::syntax_error::item::",
        stringify!(SyntaxErrorItem),
        ".fill"
    ));
    let reader = reading::new(point.worker(), point.storage());
    contract::check_with(source, SyntaxError::KINDS, |path, source| {
        point
            .verify_once(|| reader.read_at::<SyntaxError>(path, source))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
