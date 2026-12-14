//! Check `scope` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::reading;
use ryo_language::Scope;

type Input = &'static str;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("scope_populated"),
        word: Word::Succeeds,
        input: || "package p\nfunc f(){}\n",
        expect: Expect::Value(2),
    },
    Case {
        name: CaseName("scope_boundary"),
        word: Word::Succeeds,
        input: || "package p\n",
        expect: Expect::Value(1),
    },
];

#[test]
fn succeeds() {
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::scope::item::",
        stringify!(ScopeItem),
        ".fill"
    ));
    let reader = reading::new(point.worker(), point.storage());
    check(
        &point
            .verify_once(|| {
                reader.fixture::<Scope>(
                    "scope/input.go",
                    include_str!("../../../../../../tests/fixtures/relations/scope/input.go"),
                )
            })
            .expect("one worker fill"),
        "scope",
    );
    run(CASES, Word::Succeeds, |source| {
        Ok(usize::from(
            point
                .verify_once(|| reader.reading::<Scope>("item.go", source))
                .expect("one worker fill")
                .rows,
        ))
    });
}
