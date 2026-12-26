//! Bash grammar vocabulary publication and static production closure.

use super::constants::BASH_FIXED_NAMES;
use super::interface::SyntaxServicePort;
use super::types::{self, Kind};
use crate::domain::extras::types::Extra;
use crate::domain::labels::interface::LabelsServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::author::types::FixedNames;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::{GrammarClosure, Instruments, NameText};
use strum::IntoEnumIterator as _;

ryo_language::kinds!(@names pub, types);

/// Publishes the Bash grammar vocabulary and static production closure.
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
        WalkVocabulary {
            grammar: grammar(),
            roots: vec![<&str>::from(Node::Program).into()],
            node_kinds: usize::from(ryo_language::kinds!(@count Node)).into(),
            kinds: kind_names(&self.instruments),
            fields: self.labels.names(),
            fixed: FixedNames(
                BASH_FIXED_NAMES
                    .iter()
                    .copied()
                    .map(NameText::from)
                    .collect(),
            ),
        }
    }
}

/// Static production closure bounds for pure leaf productions in the Bash grammar.
///
/// Includes all tokens and extras so lexical/extra queries are never pruned, while
/// allowing the engine to skip descending into pure terminal AST productions.
fn grammar() -> Vec<GrammarClosure> {
    let code = |node| u16::from(types::kind_bits(Kind::Node(node)));
    let lexical: Vec<u16> = Token::iter()
        .map(Kind::Token)
        .chain(Extra::iter().map(Kind::Extra))
        .map(|kind| u16::from(types::kind_bits(kind)))
        .collect();
    let leaf_nodes = [
        Node::AnsiCString,
        Node::ExtglobPattern,
        Node::FileDescriptor,
        Node::HeredocContent,
        Node::HeredocEnd,
        Node::HeredocStart,
        Node::RawString,
        Node::Regex,
        Node::SpecialVariableName,
        Node::StringContent,
        Node::TestOperator,
        Node::VariableName,
        Node::Word,
    ];
    let mut rows = Vec::with_capacity(leaf_nodes.len());
    for node in leaf_nodes {
        rows.push(GrammarClosure {
            root: code(node),
            children: lexical.clone(),
            descendants: lexical.clone(),
        });
    }
    rows
}
