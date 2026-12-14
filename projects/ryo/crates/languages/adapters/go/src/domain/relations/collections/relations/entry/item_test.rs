//! Check `entry` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::reading;
use ryo_language::Entry;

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
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::entry::item::",
        stringify!(EntryItem),
        ".fill"
    ));
    let reader = reading::new(point.worker(), point.storage());
    check(
        &point
            .verify_once(|| {
                reader.fixture::<Entry>(
                    "entry/go.mod",
                    include_str!("../../../../../../tests/fixtures/relations/entry/input.go.mod"),
                )
            })
            .expect("one worker fill"),
        "entry",
    );
    run(CASES, Word::Succeeds, |source| {
        Ok(usize::from(
            point
                .verify_once(|| reader.reading::<Entry>("go.mod", source))
                .expect("one worker fill")
                .rows,
        ))
    });
}
