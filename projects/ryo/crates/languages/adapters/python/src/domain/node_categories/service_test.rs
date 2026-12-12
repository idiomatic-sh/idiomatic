//! Check which kinds can be selected as expression children.
use super::interface::NodeCategories as _;
use super::service::NodeCategoriesService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::nodes::types::{Category, Node};

/// Input syntax kind.
type Input = Node;
/// Expected ASDL category.
type Value = Category;
/// Classification is total.
type Failure = ();

/// Both selectable names and non-expression children.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_name_is_an_expression"),
        word: Word::Succeeds,
        input: || Node::Name,
        expect: Expect::Value(Category::Expression),
    },
    Case {
        name: CaseName("an_argument_list_is_a_part"),
        word: Word::Succeeds,
        input: || Node::Arguments,
        expect: Expect::Value(Category::Part),
    },
    Case {
        name: CaseName("a_pass_is_a_statement"),
        word: Word::Succeeds,
        input: || Node::Pass,
        expect: Expect::Value(Category::Statement),
    },
];

/// Classify one node using the same service as the lazy child reader.
fn subject(node: Input) -> Value {
    NodeCategoriesService::new(&crate::fixtures::contract::QuietKit).category(node)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |node| Ok(subject(node)));
}
