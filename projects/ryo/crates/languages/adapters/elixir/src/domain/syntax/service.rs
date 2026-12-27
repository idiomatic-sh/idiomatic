//! Elixir grammar vocabulary publication and static production closure.

use super::constants::ELIXIR_FIXED_NAMES;
use super::interface::SyntaxServicePort;
use super::types::{self, Kind};
use crate::domain::extras::types::Extra;
use crate::domain::labels::interface::LabelsServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::author::types::FixedNames;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::{GrammarClosure, Instruments, NameText, PointName};
use strum::IntoEnumIterator as _;

ryo_language::kinds!(@names pub, types);

/// Publishes the Elixir grammar vocabulary and static production closure.
#[derive(Clone, Debug)]
pub(super) struct SyntaxService<I, L> {
    /// Worker measurement instruments.
    instruments: I,
    /// Ordered field-name vocabulary service.
    labels: L,
}

impl<I, L> SyntaxService<I, L>
where
    I: Instruments,
    L: LabelsServicePort,
{
    /// Bind worker instruments and field-name vocabulary once per provider.
    pub(super) const fn new(instruments: I, labels: L) -> Self {
        Self {
            instruments,
            labels,
        }
    }
}

impl<I, L> SyntaxServicePort for SyntaxService<I, L>
where
    I: Instruments,
    L: LabelsServicePort,
{
    fn vocabulary(&self) -> WalkVocabulary {
        self.instruments
            .measure_leaf(PointName::from(module_path!()), || WalkVocabulary {
                grammar: grammar(),
                roots: vec![<&str>::from(Node::Source).into()],
                node_kinds: usize::from(ryo_language::kinds!(@count Node)).into(),
                kinds: kind_names(&self.instruments),
                fields: self.labels.names(),
                fixed: FixedNames(
                    ELIXIR_FIXED_NAMES
                        .iter()
                        .copied()
                        .map(NameText::from)
                        .collect(),
                ),
            })
    }
}

/// Build one `GrammarClosure` row carrying all Elixir lexical tokens and extras.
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

/// Static production closure bounds for pure leaf productions in the Elixir grammar.
fn grammar() -> Vec<GrammarClosure> {
    let leaf_nodes = [
        Node::Alias,
        Node::Atom,
        Node::Boolean,
        Node::Char,
        Node::EscapeSequence,
        Node::Float,
        Node::Identifier,
        Node::Integer,
        Node::Keyword,
        Node::Nil,
        Node::OperatorIdentifier,
        Node::QuotedContent,
        Node::SigilModifiers,
        Node::SigilName,
    ];
    let mut rows = Vec::with_capacity(leaf_nodes.len());
    for node in leaf_nodes {
        rows.push(closure_row(node, &[], &[]));
    }
    rows
}
