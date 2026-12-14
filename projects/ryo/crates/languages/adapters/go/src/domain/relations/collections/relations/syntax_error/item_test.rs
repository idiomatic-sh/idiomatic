//! Check `syntax_error` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::reading;
use ryo_language::SyntaxError;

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
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::syntax_error::item::",
        stringify!(SyntaxErrorItem),
        ".fill"
    ));
    let reader = reading::new(point.worker(), point.storage());
    check(
        &point
            .verify_once(|| {
                reader.fixture::<SyntaxError>(
                    "syntax_error/input.go",
                    include_str!(
                        "../../../../../../tests/fixtures/relations/syntax_error/input.go"
                    ),
                )
            })
            .expect("one worker fill"),
        "syntax_error",
    );
    run(CASES, Word::Succeeds, |source| {
        Ok(usize::from(
            point
                .verify_once(|| reader.reading::<SyntaxError>("item.go", source))
                .expect("one worker fill")
                .rows,
        ))
    });
}
