//! HTML5 grammar vocabulary publication and exact static child-kind closures.

use super::constants::HTML_FIXED_NAMES;
use super::interface::SyntaxServicePort;
use super::types::{self, Kind};
use crate::domain::extras::types::Extra;
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::author::types::FixedNames;
use ryo_language::connection::concepts::vocabulary::schema::{
    BuiltGrammarClosure, ClosureRowSpec, LeafClosureSpec,
};
use ryo_language::connection::concepts::vocabulary::types::{KindRange, WalkVocabulary};
use ryo_language::{GrammarClosure, Instruments, KindBits, NameText, PointName};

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

/// Contiguous kind-code range covering every HTML5 lexical token and extra kind.
const LEXICAL_KINDS: KindRange = KindRange {
    start: KindBits(ryo_language::kinds!(@count Node)),
    end: KindBits(
        ryo_language::kinds!(@count Node)
            + ryo_language::kinds!(@count Token)
            + ryo_language::kinds!(@count Extra),
    ),
};

/// Map one HTML5 `Node` to its dense vocabulary `KindBits`.
#[inline]
const fn node_bits(node: Node) -> KindBits {
    types::kind_bits(Kind::Node(node))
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
    let row = |root, children: &[Node], descendants: &[Node]| {
        closure_row(node_bits(root), children, descendants, LEXICAL_KINDS)
    };

    let mut rows = Vec::with_capacity(7_usize);
    // Leaf productions have zero AST children.
    for leaf in [
        Node::DocumentType,
        Node::Attribute,
        Node::Text,
        Node::Comment,
    ] {
        rows.push(leaf_closure_row(node_bits(leaf), LEXICAL_KINDS));
    }
    // Document direct AST children are doctypes, elements, text, and comments.
    rows.push(row(
        Node::Document,
        &[Node::DocumentType, Node::Element, Node::Text, Node::Comment],
        &all_descendants,
    ));
    // Element direct AST children are attributes, elements, text, comments, and template fragments.
    rows.push(row(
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
    rows.push(row(
        Node::DocumentFragment,
        &[Node::Element, Node::Text, Node::Comment],
        &subtree_descendants,
    ));
    rows
}

/// Build one non-leaf grammar closure row from node slices and the shared lexical range.
fn closure_row(
    root: KindBits,
    children: &[Node],
    descendants: &[Node],
    lexical: KindRange,
) -> GrammarClosure {
    let child_bits: Vec<KindBits> = children.iter().copied().map(node_bits).collect();
    let desc_bits: Vec<KindBits> = descendants.iter().copied().map(node_bits).collect();
    BuiltGrammarClosure::from(ClosureRowSpec {
        root,
        children: &child_bits,
        descendants: &desc_bits,
        lexical,
    })
    .0
}

/// Build one leaf grammar closure row over the shared lexical range.
fn leaf_closure_row(root: KindBits, lexical: KindRange) -> GrammarClosure {
    BuiltGrammarClosure::from(LeafClosureSpec { root, lexical }).0
}
