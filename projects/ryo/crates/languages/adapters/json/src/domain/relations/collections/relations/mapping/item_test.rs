//! Check `mapping` through the worker's production reader.

use super::super::fixtures::contract::{Source, check_with};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::reading::read_at;
use ryo_language::{Mapping, RelationsItem as _};

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("mapping_matches_the_typed_fixture"),
        word: Word::Succeeds,
        input: || {
            Source::fixture(
                "mapping/input.json",
                include_bytes!("../../../../../../tests/fixtures/relations/mapping/input.json"),
            )
        },
        expect: Expect::Value(4),
    },
    Case {
        name: CaseName("array_of_scalars_has_no_mapping"),
        word: Word::Succeeds,
        input: || Source::sample(b"[0]", Vec::new()),
        expect: Expect::Value(0),
    },
];

/// Run the typed reader against the case's full reference.
fn subject(source: Input) -> Value {
    check_with(source, Mapping::kinds(), read_at::<Mapping>)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
