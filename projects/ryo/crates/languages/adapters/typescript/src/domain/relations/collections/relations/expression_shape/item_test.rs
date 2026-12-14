//! Check `expression_shape` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contracts::probe;
use crate::fixtures::reading::{ExpressionShapeExpectedRow, expected_rows};
use crate::fixtures::relations;
use ryo_language::{ExpressionShape, FactAnswer, FillExtent};

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("expression_shape_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[(
                "input.ts",
                include_str!(
                    "../../../../../../tests/fixtures/relations/expression_shape/input.ts"
                ),
            )],
            expected: relations::named("expression_shape"),
        },
        expect: Expect::Value(12),
    },
    Case {
        name: CaseName("invalid_declaration_reports_incomplete_shapes"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Partial(ryo_language::PartialRows {
                cause: ryo_language::FillerSentence::from(
                    "expression shapes require a complete syntax tree".to_owned(),
                ),
                missing: ryo_language::Missing::Any,
            }),
            files: &[("boundary.ts", "const = ;")],
            expected: expected_rows::<ExpressionShapeExpectedRow>(&[]),
        },
        expect: Expect::Value(0),
    },
];

/// Read this relation through the worker and verify its expected rows and coverage.
fn subject(source: &Input) -> Value {
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::expression_shape::item::",
        stringify!(ExpressionShapeItem),
        ".fill"
    ));
    let reader = probe(point.worker(), point.storage());
    check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<ExpressionShape>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    super::super::fixtures::contract::check_projection::<ExpressionShape>(
        CASES,
        concat!(
            env!("CARGO_CRATE_NAME"),
            "::domain::expression_shapes::service::ExpressionShapesService.expression_shape_rows"
        ),
    );
    run(CASES, Word::Succeeds, |source| Ok(subject(&source)));
}
