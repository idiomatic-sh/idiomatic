//! The `nodes` vocabulary cases: each node is in the standard's category.

use super::constants::STANDARD;
use super::interface::Nodes as _;
use super::service::NodesService;
use super::types::{Category, Node};
use crate::cases::{Case, CaseName, Expect, Word, run};

/// A node.
type Input = Node;
/// Its category.
type Value = Category;
/// Infallible unit test.
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("an_at_rule_is_a_rule"),
        word: Word::Succeeds,
        input: || Node::AtRule,
        expect: Expect::Value(Category::Rule),
    },
    Case {
        name: CaseName("a_simple_block_is_a_component_value"),
        word: Word::Succeeds,
        input: || Node::SimpleBlock,
        expect: Expect::Value(Category::ComponentValue),
    },
    Case {
        name: CaseName("a_declaration_is_its_own"),
        word: Word::Succeeds,
        input: || Node::Declaration,
        expect: Expect::Value(Category::Declaration),
    },
];

/// Classifies `node` into its CSS Syntax Level 3 category.
fn subject(node: Input) -> Value {
    let kit = crate::fixtures::contract::QuietKit;
    let view =
        crate::domain::file_view::service::FileViewService::new(ryo_language::CellsService, kit);
    NodesService::new(view, kit).category(node)
}

#[test]
fn succeeds() {
    assert!(
        STANDARD.contains("CSS Syntax Module Level 3"),
        "standard reference must cite CSS Syntax Module Level 3"
    );
    run(CASES, Word::Succeeds, |node| {
        Ok::<Value, Failure>(subject(node))
    });
}
