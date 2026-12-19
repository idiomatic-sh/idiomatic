//! Check `mapping` through the worker's production reader.

use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::MappingExpectedRow;
use crate::fixtures::reading::SHOWN;
use crate::fixtures::{contract, reading};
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
                "mapping/input.toml",
                include_bytes!("../../../../../../tests/fixtures/relations/mapping/input.toml"),
            )
        },
        expect: Expect::Value(8),
    },
    Case {
        name: CaseName("empty_document_has_its_own_standard_table"),
        word: Word::Succeeds,
        input: || {
            Source::sample(
                b"",
                contract::expected_rows(&[MappingExpectedRow {
                    id: contract::node(0),
                    kind: contract::name("standard"),
                    ordinal: contract::number(0),
                    owner: contract::node(0),
                    file: contract::file(SHOWN),
                }])
                .rows,
            )
        },
        expect: Expect::Value(1),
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
    super::super::fixtures::contract::check_with(source, Mapping::KINDS, |path, source| {
        point
            .verify_once(|| reader.read_at::<Mapping>(path, source))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
