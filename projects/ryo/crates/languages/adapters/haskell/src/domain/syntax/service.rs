//! Haskell grammar vocabulary publication and static production closure.

use super::constants::HASKELL_FIXED_NAMES;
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

/// Publishes the Haskell grammar vocabulary and static production closure.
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
                roots: vec![<&str>::from(Node::Haskell).into()],
                node_kinds: usize::from(ryo_language::kinds!(@count Node)).into(),
                kinds: kind_names(&self.instruments),
                fields: self.labels.names(),
                fixed: FixedNames(
                    HASKELL_FIXED_NAMES
                        .iter()
                        .copied()
                        .map(NameText::from)
                        .collect(),
                ),
            })
    }
}

/// Build one `GrammarClosure` row carrying all Haskell lexical tokens and extras.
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

/// Static production closure bounds for pure leaf productions in the Haskell grammar.
///
/// Includes all tokens and extras so lexical/extra queries are never pruned, while
/// allowing the engine to skip descending into pure terminal AST productions.
fn grammar() -> Vec<GrammarClosure> {
    let leaf_nodes = [
        Node::AbstractFamily,
        Node::AllNames,
        Node::CallingConvention,
        Node::Char,
        Node::Constructor,
        Node::ConstructorOperator,
        Node::DerivingStrategy,
        Node::EmptyList,
        Node::Float,
        Node::ImplicitVariable,
        Node::ImportPackage,
        Node::Integer,
        Node::Label,
        Node::ModuleId,
        Node::Name,
        Node::Namespace,
        Node::Operator,
        Node::Pragma,
        Node::PrefixList,
        Node::PrefixTuple,
        Node::PrefixUnboxedSum,
        Node::PrefixUnboxedTuple,
        Node::QuasiquoteBody,
        Node::Safety,
        Node::Star,
        Node::String,
        Node::TypeRole,
        Node::UnboxedUnit,
        Node::Unit,
        Node::Variable,
        Node::Wildcard,
    ];
    let mut rows = Vec::with_capacity(leaf_nodes.len() + 2_usize);
    for node in leaf_nodes {
        rows.push(closure_row(node, &[], &[]));
    }
    rows.push(closure_row(
        Node::Module,
        &[Node::ModuleId],
        &[Node::ModuleId],
    ));
    rows
}
