//! The `shape_facts` service's cases: which expression statements of a source are written with one structure.
use super::interface::ShapeFacts as _;
use super::service::ShapeFactsService;
use super::types::ShapeBuild;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::model::types::{KeyTable, KeyTableState, TextBuffer};
use crate::domain::model_names::service::ModelNamesService;
use crate::domain::node::interface::NodeServicePort as _;
use crate::domain::node::service::NodeService;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::key_storage::KeyObservation;
use crate::fixtures::syntax_files;
use ruff_python_ast::AnyNodeRef;
use ryo_language::{Count, Dictionaries, FileTrees, FrozenDictionary, PointName};

/// A source.
#[derive(Clone, Copy)]
enum Scenario {
    Source(&'static str),
    RefusedClasses,
}
type Input = Scenario;
/// For each expression statement of the source, the text of the expression its shape's class is named by; joined by `|`.
type Value = &'static str;
type Failure = KeyTableState;

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("oversized_class_storage_stops_before_shapes_interning_and_closes_the_pass"),
        word: Word::Refuses,
        input: || Input::RefusedClasses,
        expect: Expect::Error(Failure::Partial),
    },
    Case {
        name: CaseName("parentheses_and_spacing_are_no_structure_and_an_operator_is"),
        word: Word::Succeeds,
        input: || Input::Source("a + b\n(a+b)\na - b\nb + a\n"),
        expect: Expect::Value("a+b|a+b|a - b|b + a"),
    },
    Case {
        name: CaseName("a_string_is_its_decoded_value_and_adjacent_literal_pieces_are_one"),
        word: Word::Succeeds,
        input: || Input::Source("'ab'\n\"ab\"\n'a' 'b'\nf'ab{x}'\nf'a' f'b{x}'\nf'ab{y}'\n"),
        expect: Expect::Value("ab|ab|ab|f'a' f'b{x}'|f'a' f'b{x}'|f'ab{y}'"),
    },
    Case {
        name: CaseName("a_call_is_its_callee_its_arguments_and_its_keywords"),
        word: Word::Succeeds,
        input: || {
            Input::Source(
                "f(a, k=1)\nf(a, k = 1)\nf(a, j=1)\nf(a)\nlambda x: x\nlambda x: x\nlambda y: y\n",
            )
        },
        expect: Expect::Value(
            "f(a, k = 1)|f(a, k = 1)|f(a, j=1)|f(a)|lambda x: x|lambda x: x|lambda y: y",
        ),
    },
];

fn subject(input: Input) -> Result<Value, Failure> {
    let Input::Source(source) = input else {
        return Err(preflight());
    };
    let mut shown: Vec<String> = Vec::new();
    syntax_files::with_file(source, &mut |file| {
        let mut index = KeyTable::default();
        let mut words = Dictionaries::layer(
            &ryo_language::testing::dictionaries::factory::new(QuietKit),
            &FrozenDictionary::default(),
        );
        let mut text = TextBuffer::default();
        ShapeFactsService::new(
            FileTrees::lookup(&ryo_language::testing::trees::factory::new(QuietKit)).clone(),
            crate::fixtures::contracts::spelling(),
            NodeService,
            QuietKit,
        )
        .shapes(
            file,
            &mut ShapeBuild {
                index: &mut index,
                words: &mut words,
                text: &mut text,
            },
        );
        for numbered in NodeService.typed_nodes(file) {
            if let AnyNodeRef::StmtExpr(statement) = numbered.node {
                let class = NodeService.id_of(&*statement.value).and_then(|id| {
                    index
                        .classes
                        .get(usize::try_from(u32::from(id)).unwrap_or(usize::MAX))
                        .copied()
                        .flatten()
                });
                shown.push(class.map_or_else(
                    || "-".to_owned(),
                    |found| <&str>::from(NodeService.written(file, found)).to_owned(),
                ));
            }
        }
    });
    Ok(Box::leak(shown.join("|").into_boxed_str()))
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}

/// A complete parse with a refused class vector must exit before any structural key is interned.
fn preflight() -> Failure {
    let mut index = KeyTable::default();
    index.reservations.class_count = Some(Count::from(usize::MAX));
    let probe = KeyObservation::new(PointName::from(
        "ryo_python::domain::shape_facts::service::ShapeFactsService.shapes",
    ));
    syntax_files::with_file("1\n2\n", &mut |file| {
        let mut words = Dictionaries::layer(
            &ryo_language::testing::dictionaries::factory::new(QuietKit),
            &FrozenDictionary::default(),
        );
        let mut text = TextBuffer::default();
        ShapeFactsService::new(
            FileTrees::lookup(&ryo_language::testing::trees::factory::new(probe.clone())).clone(),
            crate::domain::model_names::factory::new(
                ModelNamesService,
                ryo_language::testing::dictionaries::factory::new(probe.clone()),
                probe.clone(),
            ),
            NodeService,
            probe.clone(),
        )
        .shapes(
            file,
            &mut ShapeBuild {
                index: &mut index,
                words: &mut words,
                text: &mut text,
            },
        );
    });
    probe.check();
    assert_eq!(index.classes.len(), 0);
    assert_eq!(index.pending.len(), 0);
    assert_eq!(index.index, ryo_language::RetainedKeyIndex::default());
    index.state
}
