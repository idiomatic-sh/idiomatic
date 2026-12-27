//! CSS grammar vocabulary and exact static production closures.

use super::interface::SyntaxServicePort;
use super::types::{self, Kind};
use crate::domain::extras::types::Extra;
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::author::types::FixedNames;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::{GrammarClosure, Instruments, PointName};
use strum::IntoEnumIterator as _;

ryo_language::kinds!(@names pub(super), types);

/// Builds the CSS grammar vocabulary under the worker's instruments.
#[derive(Clone, Debug)]
pub(super) struct SyntaxService<I, F> {
    /// Worker recorder.
    instruments: I,
    /// Ordered CSS field vocabulary service.
    fields: F,
}

impl<I, F> SyntaxService<I, F>
where
    I: Instruments,
    F: FieldsServicePort,
{
    /// Bind worker instruments and field vocabulary once.
    pub(super) const fn new(instruments: I, fields: F) -> Self {
        Self {
            instruments,
            fields,
        }
    }
}

impl<I, F> SyntaxServicePort for SyntaxService<I, F>
where
    I: Instruments,
    F: FieldsServicePort,
{
    fn vocabulary(&self) -> WalkVocabulary {
        self.instruments
            .measure_leaf(PointName::from(module_path!()), || WalkVocabulary {
                grammar: grammar(),
                roots: vec![<&str>::from(Node::Stylesheet).into()],
                node_kinds: usize::from(ryo_language::kinds!(@count Node)).into(),
                kinds: kind_names(&self.instruments),
                fields: self.fields.names(),
                fixed: FixedNames(Vec::new()),
            })
    }
}

/// Build one `GrammarClosure` row carrying all CSS tokens and extras alongside `children`/`descendants`.
fn closure_row(root: Node, children: &[Node], descendants: &[Node]) -> GrammarClosure {
    let kinds = |nodes: &[Node]| {
        nodes
            .iter()
            .copied()
            .map(Kind::Node)
            .chain(Token::iter().map(Kind::Token))
            .chain(Extra::iter().map(Kind::Extra))
            .map(|kind| u16::from(types::kind_bits(kind)))
            .collect::<Vec<_>>()
    };
    GrammarClosure {
        root: u16::from(types::kind_bits(Kind::Node(root))),
        children: kinds(children),
        descendants: kinds(descendants),
    }
}

/// Exact static production closures derived from CSS Syntax Level 3 (§5.2).
fn grammar() -> Vec<GrammarClosure> {
    let all_rule_descendants = [
        Node::QualifiedRule,
        Node::AtRule,
        Node::Prelude,
        Node::Block,
        Node::Declaration,
        Node::Function,
        Node::SimpleBlock,
    ];
    let component_children = [Node::Function, Node::SimpleBlock];
    let block_children = [
        Node::Declaration,
        Node::QualifiedRule,
        Node::AtRule,
        Node::Function,
        Node::SimpleBlock,
    ];
    let rule_children = [Node::Prelude, Node::Block];

    vec![
        closure_row(
            Node::Stylesheet,
            &[Node::QualifiedRule, Node::AtRule],
            &all_rule_descendants,
        ),
        closure_row(Node::QualifiedRule, &rule_children, &all_rule_descendants),
        closure_row(Node::AtRule, &rule_children, &all_rule_descendants),
        closure_row(Node::Block, &block_children, &all_rule_descendants),
        closure_row(Node::Prelude, &component_children, &component_children),
        closure_row(Node::Declaration, &component_children, &component_children),
        closure_row(Node::Function, &component_children, &component_children),
        closure_row(Node::SimpleBlock, &component_children, &component_children),
    ]
}
