//! Check `call_argument` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::reading;
use ryo_language::CallArgument;

type Input = &'static str;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("call_argument_populated"),
        word: Word::Succeeds,
        input: || "package p\nfunc f(){ g(1,2) }\n",
        expect: Expect::Value(2),
    },
    Case {
        name: CaseName("call_argument_boundary"),
        word: Word::Succeeds,
        input: || "package p\n",
        expect: Expect::Value(0),
    },
];

#[test]
fn succeeds() {
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::call_argument::item::",
        stringify!(CallArgumentItem),
        ".fill"
    ));
    let reader = reading::new(point.worker(), point.storage());
    check(
        &point
            .verify_once(|| {
                reader.fixture::<CallArgument>(
                    "call_argument/input.go",
                    include_str!(
                        "../../../../../../tests/fixtures/relations/call_argument/input.go"
                    ),
                )
            })
            .expect("one worker fill"),
        "call_argument",
    );
    run(CASES, Word::Succeeds, |source| {
        Ok(usize::from(
            point
                .verify_once(|| reader.reading::<CallArgument>("item.go", source))
                .expect("one worker fill")
                .rows,
        ))
    });
}
