//! Check `expression_shape` through the same reader used by the worker.
use super::super::fixtures::contract;
use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::reading::ExpressionShapeExpectedRow;
use crate::fixtures::{contracts, reading, relations};
use ryo_language::ExpressionShape;
use ryo_language::Missing;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FillExtent;
use ryo_language::connection::types::FillerSentence;
use ryo_language::connection::types::PartialOrigin;
use ryo_language::connection::types::PartialRows;
use ryo_replay::PointProbe;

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
            answer: FactAnswer::Partial(PartialRows {
                origin: PartialOrigin::Unspecified,
                cause: FillerSentence::from(
                    "expression shapes require a complete syntax tree".to_owned(),
                ),
                missing: Missing::Any,
            }),
            files: &[("boundary.ts", "const = ;")],
            expected: reading::expected_rows::<ExpressionShapeExpectedRow>(&[]),
        },
        expect: Expect::Value(0),
    },
];

/// Read this relation through the worker and verify its expected rows and coverage.
fn subject(source: &Input) -> Value {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::expression_shape::item::",
        stringify!(ExpressionShapeItem),
        ".fill"
    ));
    let reader = contracts::probe(point.worker(), point.storage());
    contract::check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<ExpressionShape>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    contract::check_projection::<ExpressionShape>(
        CASES,
        concat!(
            env!("CARGO_CRATE_NAME"),
            "::domain::expression_shapes::service::ExpressionShapesService.expression_shape_rows"
        ),
    );
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(&source)));
}
