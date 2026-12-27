//! HTML5 grammar vocabulary publication and exact static child-kind closures.

use super::constants::HTML_FIXED_NAMES;
use super::interface::SyntaxServicePort;
use super::types::{self, Kind};
use crate::domain::extras::types::Extra;
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::author::types::FixedNames;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::{GrammarClosure, Instruments, NameText, PointName};
use strum::IntoEnumIterator as _;

ryo_language::kinds!(@names pub, types);

/// Publishes the HTML5 grammar vocabulary and exact static production closures.
#[derive(Clone, Debug)]
pub(super) struct SyntaxService<I, F> {
    /// Worker measurement instruments.
    instruments: I,
    /// Ordered field-name vocabulary service.
    fields: F,
}

impl<I: Instruments, F: FieldsServicePort> SyntaxService<I, F> {
    /// Bind worker instruments and field-name service once.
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
                roots: vec![<&str>::from(Node::Document).into()],
                node_kinds: usize::from(ryo_language::kinds!(@count Node)).into(),
                kinds: kind_names(&self.instruments),
                fields: self.fields.names(),
                fixed: FixedNames(
                    HTML_FIXED_NAMES
                        .iter()
                        .copied()
                        .map(NameText::from)
                        .collect(),
                ),
            })
    }
}

/// Exact static child-kind and descendant-kind closures for every HTML5 AST production.
/// Build one `GrammarClosure` row carrying all HTML lexical tokens and extras.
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

/// Static production closure bounds for HTML5 document, element, fragment, and leaf productions.
fn grammar() -> Vec<GrammarClosure> {
    let all_descendants = [
        Node::DocumentType,
        Node::Element,
        Node::Attribute,
        Node::Text,
        Node::Comment,
        Node::DocumentFragment,
    ];
    let subtree_descendants = [
        Node::Element,
        Node::Attribute,
        Node::Text,
        Node::Comment,
        Node::DocumentFragment,
    ];

    let mut rows = Vec::with_capacity(7_usize);
    // Leaf productions have zero AST children.
    for leaf in [
        Node::DocumentType,
        Node::Attribute,
        Node::Text,
        Node::Comment,
    ] {
        rows.push(closure_row(leaf, &[], &[]));
    }
    // Document direct AST children are doctypes, elements, text, and comments.
    rows.push(closure_row(
        Node::Document,
        &[Node::DocumentType, Node::Element, Node::Text, Node::Comment],
        &all_descendants,
    ));
    // Element direct AST children are attributes, elements, text, comments, and template fragments.
    rows.push(closure_row(
        Node::Element,
        &[
            Node::Attribute,
            Node::Element,
            Node::Text,
            Node::Comment,
            Node::DocumentFragment,
        ],
        &subtree_descendants,
    ));
    // DocumentFragment direct AST children are elements, text, and comments.
    rows.push(closure_row(
        Node::DocumentFragment,
        &[Node::Element, Node::Text, Node::Comment],
        &subtree_descendants,
    ));
    rows
}
