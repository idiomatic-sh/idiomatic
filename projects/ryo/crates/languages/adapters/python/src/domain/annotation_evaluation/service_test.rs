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
        crate::python_nodes(&crate::fixtures::contract::QuietKit),
        crate::fixtures::contract::QuietKit,
    )
    .target(future, version)
}

#[test]
fn succeeds() {
    module_flag_metadata();
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
    run(CHECKS, Word::Succeeds, |check| {
        check();
        Ok(())
    });
}

/// Swap the annotation and assignment fields for the test tree.
struct ReversedFields<N>(N);
impl<N: crate::domain::node_projection::interface::NodePositions>
    crate::domain::node_projection::interface::NodePositions for ReversedFields<N>
{
    fn index_of(&self, position: ryo_language::Position) -> ryo_language::Count {
        self.0.index_of(position)
    }
    fn field_code(&self, field: crate::domain::labels::types::Field) -> ryo_language::FieldCode {
        use crate::domain::labels::types::Field;
        self.0.field_code(if field == Field::Annotation {
            Field::Target
        } else if field == Field::Target {
            Field::Annotation
        } else {
            field
        })
    }
}

fn selected_fields_determine_which_subtree_is_evaluated() {
    use crate::domain::node_projection::interface::NodeWords as _;
    let reader = AnnotationEvaluationService::new(
        ReversedFields(crate::python_nodes(&crate::fixtures::contract::QuietKit)),
        crate::fixtures::contract::QuietKit,
    );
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
                        crate::python_nodes(&crate::fixtures::contract::QuietKit)
                            .written(file, row.root),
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

/// Unknown module metadata must never be treated as an explicit negative.
fn module_flag_metadata() {
    use crate::domain::nodes::types::Node;
    use crate::domain::syntax::{
        constants::MODULE_FUTURE_ANNOTATIONS,
        service::{kind_bits, kinds},
        types::Kind,
    };
    use crate::fixtures::contract::QuietKit;
    use ryo_language::{Count, FieldCode, FileTrees as _, NameText, Offset, TreeWrite as _};
    let reader = AnnotationEvaluationService::new(crate::python_nodes(&QuietKit), QuietKit);
    for (property, expected) in [
        (None, None),
        (Some("mistyped"), None),
        (Some("enabled"), Some(Flag::Raised)),
        (Some("disabled"), Some(Flag::Lowered)),
    ] {
        let mut table = ryo_language::FileTreeFactory::new(QuietKit).empty();
        let mut tree = ryo_language::writer(&mut table, Count::from(kinds().count()));
        tree.enter_node(
            kind_bits(Kind::Node(Node::Module)),
            FieldCode::from(0_u16),
            Offset::from(0_u32),
        );
        if let Some(value) = property {
            tree.node_property(MODULE_FUTURE_ANNOTATIONS, NameText::from(value));
        }
        tree.leave_node(Offset::from(0_u32));
        assert_eq!(
            reader.future_annotations(ryo_language::finished(&mut tree)),
            expected,
            "{property:?}"
        );
    }
}
