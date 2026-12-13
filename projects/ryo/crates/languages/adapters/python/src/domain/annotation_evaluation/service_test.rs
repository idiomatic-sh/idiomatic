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
    AnnotationEvaluationService::new(
        crate::domain::node::service::NodeService,
        crate::fixtures::contract::QuietKit,
    )
    .target(future, version)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
    run(CHECKS, Word::Succeeds, |check| {
        check();
        Ok(())
    });
}

/// Swap the annotation and assignment fields for the test tree.
struct ReversedFields;
impl crate::domain::node::interface::NodePositions for ReversedFields {
    fn index_of(&self, position: ryo_language::Position) -> ryo_language::Count {
        crate::domain::node::service::NodeService.index_of(position)
    }
    fn field_code(&self, field: crate::domain::labels::types::Field) -> ryo_language::FieldCode {
        use crate::domain::labels::types::Field;
        crate::domain::node::service::NodeService.field_code(if field == Field::Annotation {
            Field::Target
        } else if field == Field::Target {
            Field::Annotation
        } else {
            field
        })
    }
}

fn selected_fields_determine_which_subtree_is_evaluated() {
    use crate::domain::node::interface::NodeWords as _;
    let reader =
        AnnotationEvaluationService::new(ReversedFields, crate::fixtures::contract::QuietKit);
    crate::fixtures::syntax_files::with_file("result: int\n", &mut |file| {
        let mut roots = Vec::new();
        reader.rows(
            file.table,
            Target {
                future: PostponeFuture::Disabled,
                timing: TargetTiming::Immediate,
            },
            file.tree.segments.iter().map(|segment| segment.root),
            &mut super::types::AnnotationScratch::default(),
            &mut |row| {
                if row.id == row.root {
                    roots.push(<&str>::from(
                        crate::domain::node::service::NodeService.written(file, row.root),
                    ));
                }
            },
        );
        assert_eq!(roots, ["result"]);
    });
}

/// Substitution checks over a complete syntax tree.
const CHECKS: &[Case<fn(), (), ()>] = &[Case {
    name: CaseName("selected_fields_determine_which_subtree_is_evaluated"),
    word: Word::Succeeds,
    input: || selected_fields_determine_which_subtree_is_evaluated,
    expect: Expect::Value(()),
}];
