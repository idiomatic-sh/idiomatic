//! Check `string_literal` through the worker's configured reader.
use super::super::fixtures::contract;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::reading;
use ryo_language::StringLiteral;
use ryo_replay::PointProbe;

type Input = &'static str;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("string_literal_populated"),
        word: Word::Succeeds,
        input: || "package p\nvar a = \"s\"\n",
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("string_literal_boundary"),
        word: Word::Succeeds,
        input: || "package p\n",
        expect: Expect::Value(0),
    },
];

#[test]
fn succeeds() {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::string_literal::item::",
        stringify!(StringLiteralItem),
        ".fill"
    ));
    let reader = reading::new(point.worker(), point.storage());
    let path = "string_literal/input.go";
    let input = include_str!("../../../../../../tests/fixtures/relations/string_literal/input.go");
    let sample = point
        .verify_once(|| reader.reading::<StringLiteral>(path, input))
        .expect("one worker fill");
    contract::check(
        &reading::reading::<StringLiteral>(&sample, path, input),
        "string_literal",
    );
    cases::run(CASES, Word::Succeeds, |source| {
        Ok(usize::from(
            point
                .verify_once(|| reader.reading::<StringLiteral>("item.go", source))
                .expect("one worker fill")
                .rows,
        ))
    });
}
