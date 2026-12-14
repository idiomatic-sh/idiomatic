//! Check `mapping` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::reading;
use ryo_language::Mapping;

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
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::mapping::item::",
        stringify!(MappingItem),
        ".fill"
    ));
    let reader = reading::new(point.worker(), point.storage());
    check(
        &point
            .verify_once(|| {
                reader.fixture::<Mapping>(
                    "mapping/go.mod",
                    include_str!("../../../../../../tests/fixtures/relations/mapping/input.go.mod"),
                )
            })
            .expect("one worker fill"),
        "mapping",
    );
    run(CASES, Word::Succeeds, |source| {
        Ok(usize::from(
            point
                .verify_once(|| reader.reading::<Mapping>("go.mod", source))
                .expect("one worker fill")
                .rows,
        ))
    });
}
