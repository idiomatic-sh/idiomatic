//! The `type_facts` service's cases: the basic type of each expression statement of a source.
use super::interface::TypeFactsServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::expression_types::types::{BasicType, Resolution, TypeResolutions};
use crate::domain::node::interface::NodeServicePort as _;
use crate::domain::nodes::types::Node;
use crate::fixtures as syntax_files;
use crate::fixtures::SyntaxFixture;
use crate::fixtures::contract::QuietKit;
use ruff_python_ast::{AnyNodeRef, PySourceType};
use ruff_python_parser::ParseOptions;
use ryo_language::Position;
use ryo_language::TreesServicePort as FileTrees;

/// A source.
type Input = &'static str;
/// The type of each expression statement of the source, in the order they are written, joined by `|`.
type Value = &'static str;
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_literal_and_a_display_have_the_type_they_build"),
        word: Word::Succeeds,
        input: || "1\n'a'\n[a]\n{a: b}\nf'{a}'\n(a for a in b)\n",
        expect: Expect::Value(
            "Atom(Integer)|Atom(String)|Atom(List)|Atom(Dict)|Atom(String)|Atom(Generator)",
        ),
    },
    Case {
        name: CaseName("an_operation_follows_the_numeric_tower_and_refuses_what_python_refuses"),
        word: Word::Succeeds,
        input: || "1 + 1.0\nTrue + 1\n1 / 2\n'a' + 1\n-'a'\nnot a\n'a' % b\n",
        expect: Expect::Value(
            "Atom(Float)|Atom(Integer)|Atom(Float)|TypeError|TypeError|Atom(Boolean)|Atom(String)",
        ),
    },
    Case {
        name: CaseName("branches_are_a_union_and_an_included_type_folds_into_the_wider"),
        word: Word::Succeeds,
        input: || "1 if a else 'b'\n1 if a else 2.0\n1 or 'a' or None\na or 1\n",
        expect: Expect::Value(
            "Union([Integer, String])|Atom(Float)|Union([Integer, String, Null])|Unknown",
        ),
    },
];

fn subject(source: Input) -> &'static str {
    let mut shown: Vec<String> = Vec::new();
    syntax_files::with_file(source, &mut |file| {
        let mut types = TypeResolutions::default();
        super::factory::new(
            crate::fixtures::contracts::nodes(),
            crate::domain::literal_facts::factory::new(
                crate::fixtures::contracts::spelling(),
                crate::fixtures::contracts::nodes(),
                QuietKit,
            ),
            QuietKit,
        )
        .resolutions(file, &mut types);
        for numbered in crate::fixtures::contracts::nodes().typed_nodes(file) {
            if let AnyNodeRef::StmtExpr(statement) = numbered.node
                && let Some(found) = Option::<Position>::from(
                    crate::fixtures::contracts::nodes().id_of(&*statement.value),
                )
                .and_then(|id| types.get(usize::try_from(u32::from(id)).unwrap_or(usize::MAX)))
            {
                shown.push(format!("{found:?}"));
            }
        }
    });
    Box::leak(shown.join("|").into_boxed_str())
}

/// Statements have no value, while the expression nested in the statement does.
fn check(service: &impl TypeFactsServicePort) {
    let source = "1\n";
    let parsed =
        ruff_python_parser::parse_unchecked(source, ParseOptions::from(PySourceType::Python));
    let table = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let walked = SyntaxFixture::new(source, parsed.syntax(), table);
    let file = walked.file();
    let integer = Resolution::Atom(BasicType::Integer);
    let float = Resolution::Atom(BasicType::Float);
    let literal = file
        .nodes
        .iter()
        .copied()
        .find(|node| node.as_expr_ref().is_some())
        .expect("literal");
    assert_eq!(service.resolution(literal, &[]), integer);
    assert_eq!(service.union(integer.clone(), float.clone()), float);
    assert_eq!(service.binary(Node::Div, &integer, &integer), float);
    let expected = TypeResolutions(vec![Resolution::Unknown, Resolution::Unknown, integer]);
    let mut actual = TypeResolutions::default();
    assert_ne!(actual, expected);
    service.resolutions(&file, &mut actual);
    assert_eq!(actual, expected);
}
#[test]
fn succeeds() {
    check(&super::factory::new(
        crate::fixtures::contracts::nodes(),
        crate::domain::literal_facts::factory::new(
            crate::fixtures::contracts::spelling(),
            crate::fixtures::contracts::nodes(),
            QuietKit,
        ),
        QuietKit,
    ));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
