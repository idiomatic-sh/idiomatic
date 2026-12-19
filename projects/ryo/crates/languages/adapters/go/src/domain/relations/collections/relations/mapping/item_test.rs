//! Check `mapping` through the worker's configured reader.

use super::super::fixtures::contract;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::reading;
use ryo_language::Mapping;
use ryo_replay::PointProbe;
type Input = &'static str;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("mapping_populated"),
        word: Word::Succeeds,
        input: || "module m\nrequire (\n example.com/x v1.0.0\n)\n",
        expect: Expect::Value(2),
    },
    Case {
        name: CaseName("mapping_boundary"),
        word: Word::Succeeds,
        input: || "module m\n",
        expect: Expect::Value(1),
    },
];

#[test]
fn succeeds() {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::mapping::item::",
        stringify!(MappingItem),
        ".fill"
    ));
    let reader = reading::new(point.worker(), point.storage());
    let path = "mapping/go.mod";
    let input = include_str!("../../../../../../tests/fixtures/relations/mapping/input.go.mod");
    let sample = point
        .verify_once(|| reader.reading::<Mapping>(path, input))
        .expect("one worker fill");
    contract::check(
        &reading::reading::<Mapping>(&sample, path, input),
        "mapping",
    );
    cases::run(CASES, Word::Succeeds, |source| {
        Ok(usize::from(
            point
                .verify_once(|| reader.reading::<Mapping>("go.mod", source))
                .expect("one worker fill")
                .rows,
        ))
    });
}
