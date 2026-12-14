//! Unit tests for the `annotation_evaluation` service.

use super::interface::AnnotationEvaluation;
use super::service::AnnotationEvaluationService;
use super::types::{EvaluationRow, PostponeFuture, Target, TargetTiming};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::labels::types::Field;
use crate::domain::node::interface::NodeIndexServicePort;
use crate::domain::node::service::NodeService;
use crate::domain::standard_library::types::{PythonMajor, PythonMinor, TargetVersion};
use crate::fixtures::contract::QuietKit;
use crate::fixtures::syntax_files::with_file;
use ryo_language::{Count, FieldCode, Flag, Position};
use ryo_language::{
    Instruments, MeasurementCount, OutcomeName, PointName, name_literal, position_from_le_bytes,
};
use std::cell::RefCell;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

enum Input {
    Classify(Option<Flag>, TargetVersion),
    Traverse,
}

#[derive(Debug, PartialEq, Eq)]
enum Value {
    Classified(Target),
    Annotation([EvaluationRow; 2]),
}
type Failure = ();

/// Case rows verifying PEP 563 / PEP 649 target-version classification.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("py313_without_future_is_immediate"),
        word: Word::Succeeds,
        input: || {
            Input::Classify(
                Some(Flag::Lowered),
                TargetVersion {
                    major: PythonMajor(3_i64),
                    minor: PythonMinor(13_i64),
                },
            )
        },
        expect: Expect::Value(Value::Classified(Target {
            future: PostponeFuture::Disabled,
            timing: TargetTiming::Immediate,
        })),
    },
    Case {
        name: CaseName("py314_without_future_is_native"),
        word: Word::Succeeds,
        input: || {
            Input::Classify(
                Some(Flag::Lowered),
                TargetVersion {
                    major: PythonMajor(3_i64),
                    minor: PythonMinor(14_i64),
                },
            )
        },
        expect: Expect::Value(Value::Classified(Target {
            future: PostponeFuture::Disabled,
            timing: TargetTiming::Native,
        })),
    },
    Case {
        name: CaseName("future_annotations_enabled_sets_enabled"),
        word: Word::Succeeds,
        input: || {
            Input::Classify(
                Some(Flag::Raised),
                TargetVersion {
                    major: PythonMajor(3_i64),
                    minor: PythonMinor(12_i64),
                },
            )
        },
        expect: Expect::Value(Value::Classified(Target {
            future: PostponeFuture::Enabled,
            timing: TargetTiming::Immediate,
        })),
    },
    Case {
        name: CaseName("selected_index_and_kit_observe_the_same_eager_annotation"),
        word: Word::Succeeds,
        input: || Input::Traverse,
        expect: Expect::Value(Value::Annotation([
            EvaluationRow {
                id: position_from_le_bytes(3_u32.to_le_bytes()),
                root: position_from_le_bytes(3_u32.to_le_bytes()),
                evaluation: name_literal(b"eager"),
                mode: name_literal(b"eager"),
            },
            EvaluationRow {
                id: position_from_le_bytes(7_u32.to_le_bytes()),
                root: position_from_le_bytes(3_u32.to_le_bytes()),
                evaluation: name_literal(b"eager"),
                mode: name_literal(b"eager"),
            },
        ])),
    },
];

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| match input {
        Input::Classify(future, version) => Ok(Value::Classified(
            AnnotationEvaluationService::new(NodeService, QuietKit).target(future, version),
        )),
        Input::Traverse => check_node_index().map(Value::Annotation),
    });
}

/// Observe entry and exit on the caller's kit.
#[derive(Clone, Debug, Default)]
struct RowKit(Arc<AtomicUsize>);

impl Instruments for RowKit {
    type Start = PointName;
    fn enter(&self, point: PointName) -> Self::Start {
        assert_eq!(
            point,
            PointName::from(
                "ryo_python::domain::annotation_evaluation::service::AnnotationEvaluationService.rows"
            )
        );
        assert_eq!(self.0.fetch_add(1, Ordering::SeqCst), 0);
        point
    }
    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        assert_eq!(
            start,
            PointName::from(
                "ryo_python::domain::annotation_evaluation::service::AnnotationEvaluationService.rows"
            )
        );
        assert_eq!(counts.len(), 0);
        assert_eq!(self.0.fetch_add(1, Ordering::SeqCst), 1);
    }
    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Record both field selection and the position reads made inside annotation traversal.
struct MeasuredIndex<'a> {
    annotation: Field,
    fields: &'a RefCell<Vec<Field>>,
    reads: &'a RefCell<Vec<Position>>,
}

impl NodeIndexServicePort for MeasuredIndex<'_> {
    fn index_of(&self, position: Position) -> Count {
        self.reads.borrow_mut().push(position);
        NodeService.index_of(position)
    }

    fn field_code(&self, field: Field) -> FieldCode {
        self.fields.borrow_mut().push(field);
        NodeService.field_code(if field == Field::Annotation {
            self.annotation
        } else {
            field
        })
    }
}

/// A variable annotation uses the linked index for detection and for its root.
fn check_node_index() -> Result<[EvaluationRow; 2], Failure> {
    let mut actual = Vec::new();
    with_file("value: int\n", &mut |file| {
        let fields = RefCell::new(Vec::new());
        let reads = RefCell::new(Vec::new());
        let measured = MeasuredIndex {
            annotation: Field::Annotation,
            fields: &fields,
            reads: &reads,
        };
        let ordinary = AnnotationEvaluationService::new(NodeService, QuietKit);
        let kit = RowKit::default();
        let linked = AnnotationEvaluationService::new(measured, kit.clone());
        assert_eq!(ordinary.has_annotation(file.table), Flag::Raised);
        assert_eq!(linked.has_annotation(file.table), Flag::Raised);
        assert_eq!(*fields.borrow(), [Field::Annotation, Field::Returns]);
        fields.borrow_mut().clear();
        let expected = rows(&ordinary, file.table);
        actual = rows(&linked, file.table);
        assert_eq!(actual, expected);
        assert_eq!(kit.0.load(Ordering::SeqCst), 2);
        assert_eq!(
            *fields.borrow(),
            [
                Field::Body,
                Field::Elt,
                Field::Generators,
                Field::Iter,
                Field::Target,
                Field::Annotation
            ]
        );
        assert!(reads.borrow().contains(&Position::from(3)));
        assert!(reads.borrow().contains(&Position::from(7)));

        // The input has no return annotation. Redirecting that single lookup
        // must change both detection and traversal on the same parsed file.
        let redirected = AnnotationEvaluationService::new(
            MeasuredIndex {
                annotation: Field::Returns,
                fields: &fields,
                reads: &reads,
            },
            QuietKit,
        );
        assert_eq!(redirected.has_annotation(file.table), Flag::Lowered);
        assert_eq!(rows(&redirected, file.table), Vec::<EvaluationRow>::new());
    });
    actual.try_into().map_err(|_unexpected| ())
}

/// Both readers should identify the same eager root.
fn rows(
    service: &impl AnnotationEvaluation,
    table: &ryo_language::FileTree<QuietKit>,
) -> Vec<EvaluationRow> {
    let mut result = Vec::new();
    service.rows(
        table,
        Target {
            future: PostponeFuture::Disabled,
            timing: TargetTiming::Immediate,
        },
        [],
        &mut super::types::AnnotationScratch::default(),
        &mut |row| result.push(row),
    );
    result
}
