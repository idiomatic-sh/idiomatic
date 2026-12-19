//! Check `mapping` through the worker's production reader.
use super::super::fixtures::contract;
use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::reading;
use ryo_language::Mapping;
use ryo_language::RelationsItem as _;
use ryo_replay::PointProbe;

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
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::mapping::item::",
        stringify!(MappingItem),
        ".fill"
    ));
    let reader = reading::new(point.worker(), point.storage());
    contract::check_with(source, Mapping::KINDS, |path, source| {
        point
            .verify_once(|| reader.read_at::<Mapping>(path, source))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
