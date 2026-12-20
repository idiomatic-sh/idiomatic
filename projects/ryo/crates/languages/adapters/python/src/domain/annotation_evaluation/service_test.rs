//! Unit tests for the `annotation_evaluation` service.
use super::interface::AnnotationEvaluationServicePort;
use super::interface::AnnotationTraversalServicePort as _;
use super::types::FutureAnnotationsFlag;
use super::types::{AnnotationScratch, EvaluationRow, PostponeFuture, Target, TargetTiming};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::labels::types::Field;
use crate::domain::node::interface::NodeIndexServicePort;
use crate::domain::qualification::types::{PythonMajor, PythonMinor};
use crate::domain::standard_library::types::TargetVersion;
use crate::fixtures as syntax_files;
use crate::fixtures::SyntaxFixture;
use crate::fixtures::contract::QuietKit;
use ruff_python_ast::PySourceType;
use ruff_python_parser::ParseOptions;
use ryo_language::Count;
use ryo_language::FieldCode;
use ryo_language::Flag;
use ryo_language::Instruments;
use ryo_language::MeasurementCount;
use ryo_language::NameText;
use ryo_language::OutcomeName;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::TreesServicePort as FileTrees;
use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

type Input = Scenario;

#[derive(Clone, Copy)]
enum Scenario {
    Classify(Option<Flag>, TargetVersion),
    Traverse,
}

type Value = Answer;

#[derive(Debug, PartialEq, Eq)]
enum Answer {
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
                id: Position(3_u32),
                root: Position(3_u32),
                evaluation: NameText("eager"),
                mode: NameText("eager"),
            },
            EvaluationRow {
                id: Position(7_u32),
                root: Position(3_u32),
                evaluation: NameText("eager"),
                mode: NameText("eager"),
            },
        ])),
    },
];

fn subject(input: Input) -> Result<Value, Failure> {
    match input {
        Input::Classify(future, version) => Ok(Value::Classified(
            super::factory::new(
                crate::domain::node::factory::new(ryo_provider_fixtures::cells(QuietKit), QuietKit),
                QuietKit,
            )
            .target(FutureAnnotationsFlag::from(future), version),
        )),
        Input::Traverse => check_node_index().map(Value::Annotation),
    }
}

#[test]
fn succeeds() {
    check(&super::factory::new(
        crate::domain::node::factory::new(ryo_provider_fixtures::cells(QuietKit), QuietKit),
        QuietKit,
    ));
    cases::run(CASES, Word::Succeeds, subject);
}

/// One eager annotation emits the root and its child in file order.
fn check(service: &impl AnnotationEvaluationServicePort) {
    let source = "value: int\n";
    let parsed =
        ruff_python_parser::parse_unchecked(source, ParseOptions::from(PySourceType::Python));
    let fixture = SyntaxFixture::new(
        source,
        parsed.syntax(),
        FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit)),
    );
    let file = fixture.file();
    let eager = Target {
        future: PostponeFuture::Disabled,
        timing: TargetTiming::Immediate,
    };
    assert_eq!(service.has_annotation(file.table), Flag::Raised);
    assert_eq!(
        service.target(
            FutureAnnotationsFlag::Reported(Flag::Lowered),
            TargetVersion {
                major: PythonMajor(3),
                minor: PythonMinor(13)
            }
        ),
        eager
    );
    let expected = [3, 7].map(|id| EvaluationRow {
        id: Position::from(id),
        root: Position::from(3),
        evaluation: NameText("eager"),
        mode: NameText("eager"),
    });
    let mut scratch = AnnotationScratch::default();
    assert_eq!(
        traversal(service, &mut scratch)
            .rows(file.table, eager, [])
            .collect::<Vec<_>>(),
        expected
    );
    assert_eq!(
        traversal(service, &mut scratch)
            .rows(file.table, Target::default(), [])
            .collect::<Vec<_>>(),
        Vec::<EvaluationRow>::new()
    );
    let kit = RowKit::default();
    let measured = super::factory::new(
        crate::domain::node::factory::new(ryo_provider_fixtures::cells(QuietKit), QuietKit),
        kit.clone(),
    );
    let mut rows = traversal(&measured, &mut scratch).rows(file.table, eager, [expected[1].id]);
    assert_eq!(rows.next(), Some(expected[0]));
    assert_eq!(kit.0.load(Ordering::SeqCst), 1);
    drop(rows);
    assert_eq!(kit.0.load(Ordering::SeqCst), 2);
    // A partial traversal must leave no exclusions behind on the next use.
    assert_eq!(
        traversal(service, &mut scratch)
            .rows(file.table, eager, [])
            .collect::<Vec<_>>(),
        expected
    );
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
        Count::from(usize::try_from(u32::from(position)).unwrap_or(usize::MAX))
    }

    fn field_code(&self, field: Field) -> FieldCode {
        self.fields.borrow_mut().push(field);
        FieldCode::from(if field == Field::Annotation {
            self.annotation
        } else {
            field
        })
    }
}

/// A variable annotation uses the linked index for detection and for its root.
fn check_node_index() -> Result<[EvaluationRow; 2], Failure> {
    let mut actual = None;
    syntax_files::with_file("value: int\n", &mut |file| {
        let fields = RefCell::new(Vec::new());
        let reads = RefCell::new(Vec::new());
        let measured = MeasuredIndex {
            annotation: Field::Annotation,
            fields: &fields,
            reads: &reads,
        };
        let ordinary = super::factory::new(
            crate::domain::node::factory::new(ryo_provider_fixtures::cells(QuietKit), QuietKit),
            QuietKit,
        );
        let kit = RowKit::default();
        let linked = super::factory::new(measured, kit.clone());
        assert_eq!(ordinary.has_annotation(file.table), Flag::Raised);
        assert_eq!(linked.has_annotation(file.table), Flag::Raised);
        assert_eq!(*fields.borrow(), [Field::Annotation, Field::Returns]);
        fields.borrow_mut().clear();
        let eager = Target {
            future: PostponeFuture::Disabled,
            timing: TargetTiming::Immediate,
        };
        let mut scratch = AnnotationScratch::default();
        let mut linked_rows = traversal(&linked, &mut scratch).rows(file.table, eager, []);
        let [Some(root), Some(child), None] = std::array::from_fn(|_| linked_rows.next()) else {
            return;
        };
        actual = Some([root, child]);
        drop(linked_rows);
        assert!(
            traversal(&ordinary, &mut scratch)
                .rows(file.table, eager, [])
                .eq([root, child]),
            "the selected node index must preserve every eager annotation row"
        );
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
        let redirected = super::factory::new(
            MeasuredIndex {
                annotation: Field::Returns,
                fields: &fields,
                reads: &reads,
            },
            QuietKit,
        );
        assert_eq!(redirected.has_annotation(file.table), Flag::Lowered);
        assert_eq!(
            traversal(&redirected, &mut scratch)
                .rows(file.table, eager, [])
                .next(),
            None
        );
    });
    actual.ok_or(())
}

/// Borrow the selected evaluator and reader-local storage together.
fn traversal<'a, S>(service: &'a S, storage: &'a mut AnnotationScratch) -> S::Traversal<'a>
where
    S: AnnotationEvaluationServicePort,
{
    S::Traversal::from((service, storage))
}
