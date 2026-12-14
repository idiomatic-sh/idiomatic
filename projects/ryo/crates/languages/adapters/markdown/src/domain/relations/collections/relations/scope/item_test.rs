//! Check `scope` through the worker's production reader.

use super::super::fixtures::contract::{Source, check_with};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contract::{ScopeExpectedRow, expected_rows, file, node, span};
use crate::fixtures::reading;
use crate::fixtures::reading::SHOWN;
use ryo_language::{RelationsItem as _, Scope};

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("scope_matches_the_typed_fixture"),
        word: Word::Succeeds,
        input: || {
            Source::fixture(
                ryo_language::Relation::Scope,
                "scope/input.md",
                include_bytes!("../../../../../../tests/fixtures/relations/scope/input.md"),
            )
        },
        expect: Expect::Value(6),
    },
    Case {
        name: CaseName("text_without_a_section_stays_in_the_document_scope"),
        word: Word::Succeeds,
        input: || {
            Source::sample(
                b"x",
                expected_rows(&[ScopeExpectedRow {
                    parent: node(0),
                    child: node(0),
                    file: file(SHOWN),
                    span: span((1, 1), (1, 2)),
                }])
                .rows,
            )
        },
        expect: Expect::Value(1),
    },
];

/// Run the typed reader against the case's full reference.
fn subject(source: Input) -> Value {
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::scope::item::",
        stringify!(ScopeItem),
        ".fill"
    ));
    let reader = reading::new(point.worker(), point.storage());
    check_with(source, Scope::kinds(), |path, source| {
        point
            .verify_once(|| reader.read_at::<Scope>(path, source))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
