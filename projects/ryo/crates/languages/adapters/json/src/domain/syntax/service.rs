//! JSON grammar vocabulary publication and exact static child-kind closures.

use super::constants::JSON_FIXED_NAMES;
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

/// Publishes the JSON grammar vocabulary and exact static production closures.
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
            roots: vec![<&str>::from(Node::JsonText).into()],
            node_kinds: usize::from(ryo_language::kinds!(@count Node)).into(),
            kinds: kind_names(&self.instruments),
            fields: self.fields.names(),
            fixed: FixedNames(
                JSON_FIXED_NAMES
                    .iter()
                    .copied()
                    .map(NameText::from)
                    .collect(),
            ),
        }
    }
}

/// Exact static child-kind and descendant-kind closures for every JSON AST production.
///
/// Includes all lexical tokens and extras so token queries are never pruned, while letting
/// the engine skip leaf scalar subtrees and prune unreachable container shapes.
fn grammar() -> Vec<GrammarClosure> {
    let code = |node| u16::from(types::kind_bits(Kind::Node(node)));
    let lexical: Vec<u16> = Token::iter()
        .map(Kind::Token)
        .chain(Extra::iter().map(Kind::Extra))
        .map(|kind| u16::from(types::kind_bits(kind)))
        .collect();
    let all_values = [
        Node::Object,
        Node::Array,
        Node::String,
        Node::Number,
        Node::Boolean,
        Node::Null,
    ];
    let all_descendants: Vec<u16> = [
        Node::Object,
        Node::Member,
        Node::Array,
        Node::String,
        Node::Number,
        Node::Boolean,
        Node::Null,
    ]
    .into_iter()
    .map(code)
    .chain(lexical.iter().copied())
    .collect();

    let mut rows = Vec::with_capacity(8_usize);
    // Leaf scalar productions have zero AST children.
    for leaf in [Node::String, Node::Number, Node::Boolean, Node::Null] {
        rows.push(GrammarClosure {
            root: code(leaf),
            children: lexical.clone(),
            descendants: lexical.clone(),
        });
    }
    // Object direct AST children are strictly Member nodes.
    let object_children: Vec<u16> = core::iter::once(code(Node::Member))
        .chain(lexical.iter().copied())
        .collect();
    rows.push(GrammarClosure {
        root: code(Node::Object),
        children: object_children,
        descendants: all_descendants.clone(),
    });
    // JsonText, Member, and Array direct AST children are JSON values (Member also has String name).
    let value_children: Vec<u16> = all_values
        .into_iter()
        .map(code)
        .chain(lexical.iter().copied())
        .collect();
    for container in [Node::JsonText, Node::Member, Node::Array] {
        rows.push(GrammarClosure {
            root: code(container),
            children: value_children.clone(),
            descendants: all_descendants.clone(),
        });
    }
    rows
}
