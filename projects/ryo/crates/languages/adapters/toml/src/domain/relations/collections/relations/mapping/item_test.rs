//! Check `mapping` through the worker's production reader.

use super::super::fixtures::contract::{Source, check_with};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contract::{MappingExpectedRow, expected_rows, file, name, node, number};
use crate::fixtures::reading::SHOWN;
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
                expected_rows(&[MappingExpectedRow {
                    id: node(0),
                    kind: name("standard"),
                    ordinal: number(0),
                    owner: node(0),
                    file: file(SHOWN),
                }])
                .rows,
            )
        },
        expect: Expect::Value(1),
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
