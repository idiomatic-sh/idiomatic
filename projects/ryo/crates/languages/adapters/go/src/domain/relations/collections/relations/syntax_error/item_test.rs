//! Check `syntax_error` through the worker's configured reader.

use super::super::fixtures::contract;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::reading;
use ryo_language::SyntaxError;
use ryo_replay::PointProbe;
type Input = &'static str;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("syntax_error_populated"),
        word: Word::Succeeds,
        input: || "package p\nfunc (\n",
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("syntax_error_boundary"),
        word: Word::Succeeds,
        input: || "package p\n",
        expect: Expect::Value(0),
    },
];

#[test]
fn succeeds() {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::syntax_error::item::",
        stringify!(SyntaxErrorItem),
        ".fill"
    ));
    let reader = reading::new(point.worker(), point.storage());
    let path = "syntax_error/input.go";
    let input = include_str!("../../../../../../tests/fixtures/relations/syntax_error/input.go");
    let sample = point
        .verify_once(|| reader.reading::<SyntaxError>(path, input))
        .expect("one worker fill");
    contract::check(
        &reading::reading::<SyntaxError>(&sample, path, input),
        "syntax_error",
    );
    cases::run(CASES, Word::Succeeds, |source| {
        Ok(usize::from(
            point
                .verify_once(|| reader.reading::<SyntaxError>("item.go", source))
                .expect("one worker fill")
                .rows,
        ))
    });
}
