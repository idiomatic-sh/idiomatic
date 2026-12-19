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
                "syntax_error/input.html",
                include_bytes!(
                    "../../../../../../tests/fixtures/relations/syntax_error/input.html"
                ),
            )
        },
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("well_formed_document_has_no_diagnostic"),
        word: Word::Succeeds,
        input: || Source::sample(b"<!doctype html><title>ok</title><p>text</p>", Vec::new()),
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
