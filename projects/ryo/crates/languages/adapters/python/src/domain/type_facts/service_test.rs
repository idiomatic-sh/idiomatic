//! The `type_facts` service's cases: the basic type of each expression statement of a source.

use super::interface::TypeFacts as _;
use super::service::TypeFactsService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::node_projection::interface::IndexNodes as _;
use crate::domain::node_projection::interface::NodeProjection as _;

use crate::fixtures::syntax_files::with_file;
use ruff_python_ast::AnyNodeRef;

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
    let nodes = crate::python_nodes(&crate::fixtures::contract::QuietKit);
    let mut shown: Vec<String> = Vec::new();
    with_file(source, &mut |file| {
        let mut types = Vec::new();
        TypeFactsService::new(
            nodes,
            crate::literal_facts(crate::fixtures::contract::QuietKit),
            crate::type_rows(crate::fixtures::contract::QuietKit),
            crate::fixtures::contract::QuietKit,
        )
        .resolutions(file, &mut types);
        for numbered in nodes.typed_nodes(file) {
            if let AnyNodeRef::StmtExpr(statement) = numbered.node
                && let Some(found) = nodes
                    .id_of(&*statement.value)
                    .and_then(|id| types.get(usize::try_from(u32::from(id)).unwrap_or(usize::MAX)))
            {
                shown.push(format!("{found:?}"));
            }
        }
    });
    Box::leak(shown.join("|").into_boxed_str())
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
    run(CHECKS, Word::Succeeds, |check| {
        check();
        Ok(())
    });
}

/// A literal policy that treats parsed numbers as text.
struct NumbersAsText;

impl crate::domain::literal_facts::interface::PrimitiveProperties for NumbersAsText {
    fn properties(
        &self,
        node: AnyNodeRef<'_>,
    ) -> Option<crate::domain::literal_facts::types::Properties> {
        use ryo_language::{Flag, NameText};
        matches!(node, AnyNodeRef::ExprNumberLiteral(_)).then_some(
            crate::domain::literal_facts::types::Properties {
                kind: NameText::from(crate::domain::literal_facts::constants::STRING),
                zero: Flag::Lowered,
                empty: Flag::Lowered,
                boolean: Flag::Lowered,
            },
        )
    }
}

fn selected_primitive_policy_reaches_operands_of_a_binary_expression() {
    use crate::domain::expression_types::types::{BasicType, Resolution};
    let reader = TypeFactsService::new(
        crate::python_nodes(&crate::fixtures::contract::QuietKit),
        NumbersAsText,
        crate::type_rows(crate::fixtures::contract::QuietKit),
        crate::fixtures::contract::QuietKit,
    );
    with_file("1 + 2\n", &mut |file| {
        let mut types = Vec::new();
        reader.resolutions(file, &mut types);
        let result = file
            .tree
            .nodes
            .iter()
            .zip(types)
            .find_map(|(node, ty)| matches!(node, AnyNodeRef::ExprBinOp(_)).then_some(ty));
        assert_eq!(result, Some(Resolution::Atom(BasicType::String)));
    });
}

/// Substitution checks over a complete syntax tree.
const CHECKS: &[Case<fn(), (), ()>] = &[Case {
    name: CaseName("selected_primitive_policy_reaches_operands_of_a_binary_expression"),
    word: Word::Succeeds,
    input: || selected_primitive_policy_reaches_operands_of_a_binary_expression,
    expect: Expect::Value(()),
}];
