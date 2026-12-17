//! Check `annotation_evaluation` through the same reader used by the worker.
use super::super::fixtures::contract;
use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::{contracts, relations};
use ryo_language::AnnotationEvaluation;
use ryo_language::Missing;
use ryo_language::connection::types::PartialOrigin;
use ryo_language::connection::types::PartialRows;
use ryo_replay::PointProbe;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("annotation_evaluation_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                &[(
                    "input.py",
                    include_str!(
                        "../../../../../../tests/fixtures/relations/annotation_evaluation/input.py"
                    ),
                )],
                relations::named("annotation_evaluation"),
            )
        },
        expect: Expect::Value(16),
    },
    Case {
        name: CaseName("broken_signature_reports_incomplete_syntax"),
        word: Word::Succeeds,
        input: || {
            Source::Partial(
                "def f(:",
                PartialRows {
                    origin: PartialOrigin::Unspecified,
                    cause: "incomplete syntax for annotation-evaluation"
                        .to_owned()
                        .into(),
                    missing: Missing::Any,
                },
            )
        },
        expect: Expect::Value(0),
    },
];

/// Read and compare every case through the selected catalog relation.
fn subject(source: Input) -> Value {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::annotation_evaluation::item::",
        stringify!(AnnotationEvaluationItem),
        ".fill"
    ));
    let reader = contracts::probe(point.worker(), point.storage());
    contract::check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<AnnotationEvaluation>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
