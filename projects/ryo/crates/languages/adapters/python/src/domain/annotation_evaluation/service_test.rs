//! Unit tests for the `annotation_evaluation` service.

use super::interface::AnnotationEvaluation as _;
use super::service::AnnotationEvaluationService;
use super::types::{PostponeFuture, Target, TargetTiming};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::standard_library::types::{PythonMajor, PythonMinor, TargetVersion};
use ryo_language::Flag;

type Input = (Option<Flag>, TargetVersion);
type Value = Target;
type Failure = ();

/// Case rows verifying PEP 563 / PEP 649 target-version classification.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("py313_without_future_is_immediate"),
        word: Word::Succeeds,
        input: || {
            (
                Some(Flag::Lowered),
                TargetVersion {
                    major: PythonMajor(3_i64),
                    minor: PythonMinor(13_i64),
                },
            )
        },
        expect: Expect::Value(Target {
            future: PostponeFuture::Disabled,
            timing: TargetTiming::Immediate,
        }),
    },
    Case {
        name: CaseName("py314_without_future_is_native"),
        word: Word::Succeeds,
        input: || {
            (
                Some(Flag::Lowered),
                TargetVersion {
                    major: PythonMajor(3_i64),
                    minor: PythonMinor(14_i64),
                },
            )
        },
        expect: Expect::Value(Target {
            future: PostponeFuture::Disabled,
            timing: TargetTiming::Native,
        }),
    },
    Case {
        name: CaseName("future_annotations_enabled_sets_enabled"),
        word: Word::Succeeds,
        input: || {
            (
                Some(Flag::Raised),
                TargetVersion {
                    major: PythonMajor(3_i64),
                    minor: PythonMinor(12_i64),
                },
            )
        },
        expect: Expect::Value(Target {
            future: PostponeFuture::Enabled,
            timing: TargetTiming::Immediate,
        }),
    },
];

/// Classifies annotation evaluation mode for `(future, version)`.
fn subject((future, version): Input) -> Value {
    AnnotationEvaluationService::new(crate::fixtures::contract::QuietKit).target(future, version)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
