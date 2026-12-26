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
use ryo_language::{GrammarClosure, Instruments, NameText};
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
        WalkVocabulary {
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
        }
    }
}

/// Exact static child-kind and descendant-kind closures for every HTML5 AST production.
fn grammar() -> Vec<GrammarClosure> {
    let code = |node| u16::from(types::kind_bits(Kind::Node(node)));
    let lexical: Vec<u16> = Token::iter()
        .map(Kind::Token)
        .chain(Extra::iter().map(Kind::Extra))
        .map(|kind| u16::from(types::kind_bits(kind)))
        .collect();
    let all_descendants: Vec<u16> = [
        Node::DocumentType,
        Node::Element,
        Node::Attribute,
        Node::Text,
        Node::Comment,
        Node::DocumentFragment,
    ]
    .into_iter()
    .map(code)
    .chain(lexical.iter().copied())
    .collect();
    let subtree_descendants: Vec<u16> = [
        Node::Element,
        Node::Attribute,
        Node::Text,
        Node::Comment,
        Node::DocumentFragment,
    ]
    .into_iter()
    .map(code)
    .chain(lexical.iter().copied())
    .collect();

    let mut rows = Vec::with_capacity(7_usize);
    // Leaf productions have zero AST children.
    for leaf in [
        Node::DocumentType,
        Node::Attribute,
        Node::Text,
        Node::Comment,
    ] {
        rows.push(GrammarClosure {
            root: code(leaf),
            children: lexical.clone(),
            descendants: lexical.clone(),
        });
    }
    // Document direct AST children are doctypes, elements, text, and comments.
    let doc_children: Vec<u16> = [Node::DocumentType, Node::Element, Node::Text, Node::Comment]
        .into_iter()
        .map(code)
        .chain(lexical.iter().copied())
        .collect();
    rows.push(GrammarClosure {
        root: code(Node::Document),
        children: doc_children,
        descendants: all_descendants,
    });
    // Element direct AST children are attributes, elements, text, comments, and template fragments.
    let elem_children: Vec<u16> = [
        Node::Attribute,
        Node::Element,
        Node::Text,
        Node::Comment,
        Node::DocumentFragment,
    ]
    .into_iter()
    .map(code)
    .chain(lexical.iter().copied())
    .collect();
    rows.push(GrammarClosure {
        root: code(Node::Element),
        children: elem_children,
        descendants: subtree_descendants.clone(),
    });
    // DocumentFragment direct AST children are elements, text, and comments.
    let frag_children: Vec<u16> = [Node::Element, Node::Text, Node::Comment]
        .into_iter()
        .map(code)
        .chain(lexical.iter().copied())
        .collect();
    rows.push(GrammarClosure {
        root: code(Node::DocumentFragment),
        children: frag_children,
        descendants: subtree_descendants,
    });
    rows
}
