//! Check `directive` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::reading;
use ryo_language::Directive;

type Input = &'static str;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("directive_populated"),
        word: Word::Succeeds,
        input: || "//go:build linux\n\npackage p\n",
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("directive_boundary"),
        word: Word::Succeeds,
        input: || "package p\n",
        expect: Expect::Value(0),
    },
];

#[test]
fn succeeds() {
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::directive::item::",
        stringify!(DirectiveItem),
        ".fill"
    ));
    let reader = reading::new(point.worker(), point.storage());
    let path = "directive/input.go";
    let input = include_str!("../../../../../../tests/fixtures/relations/directive/input.go");
    let sample = point
        .verify_once(|| reader.reading::<Directive>(path, input))
        .expect("one worker fill");
    check(
        &reading::reading::<Directive>(&sample, path, input),
        "directive",
    );
    run(CASES, Word::Succeeds, |source| {
        Ok(usize::from(
            point
                .verify_once(|| reader.reading::<Directive>("item.go", source))
                .expect("one worker fill")
                .rows,
        ))
    });
}
