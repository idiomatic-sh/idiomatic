//! Check `annotation_evaluation` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contracts::probe;
use ryo_language::AnnotationEvaluation;

include!("../../../../../../tests/fixtures/relations/annotation_evaluation/expected.rs");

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
                expected(),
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
                ryo_language::PartialRows {
                    cause: "incomplete syntax for annotation-evaluation"
                        .to_owned()
                        .into(),
                    missing: ryo_language::Missing::Any,
                },
            )
        },
        expect: Expect::Value(0),
    },
];

/// Read and compare every case through the selected catalog relation.
fn subject(source: Input) -> Value {
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::annotation_evaluation::item::",
        stringify!(AnnotationEvaluationItem),
        ".fill"
    ));
    let reader = probe(point.worker(), point.storage());
    check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<AnnotationEvaluation>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
