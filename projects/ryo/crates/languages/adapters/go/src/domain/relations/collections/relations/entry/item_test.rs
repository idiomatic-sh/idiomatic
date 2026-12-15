//! Check `entry` through the worker's configured reader.
use super::super::fixtures::contract;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::reading;
use ryo_language::Entry;
use ryo_replay::PointProbe;

type Input = &'static str;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("entry_populated"),
        word: Word::Succeeds,
        input: || "module m\nrequire example.com/x v1.0.0\n",
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("entry_boundary"),
        word: Word::Succeeds,
        input: || "module m\n",
        expect: Expect::Value(0),
    },
];

#[test]
fn succeeds() {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::entry::item::",
        stringify!(EntryItem),
        ".fill"
    ));
    let reader = reading::new(point.worker(), point.storage());
    let path = "entry/go.mod";
    let input = include_str!("../../../../../../tests/fixtures/relations/entry/input.go.mod");
    let sample = point
        .verify_once(|| reader.reading::<Entry>(path, input))
        .expect("one worker fill");
    contract::check(&reading::reading::<Entry>(&sample, path, input), "entry");
    cases::run(CASES, Word::Succeeds, |source| {
        Ok(usize::from(
            point
                .verify_once(|| reader.reading::<Entry>("go.mod", source))
                .expect("one worker fill")
                .rows,
        ))
    });
}
