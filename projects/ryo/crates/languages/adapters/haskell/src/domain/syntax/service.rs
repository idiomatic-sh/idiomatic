//! Haskell grammar vocabulary publication and static production closure.

use super::constants::HASKELL_FIXED_NAMES;
use super::interface::SyntaxServicePort;
use super::types::{self, Kind};
use crate::domain::extras::types::Extra;
use crate::domain::labels::interface::LabelsServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::author::types::FixedNames;
use ryo_language::connection::concepts::vocabulary::types::{KindRange, WalkVocabulary};
use ryo_language::{GrammarClosure, Instruments, KindBits, NameText, PointName};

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

/// Static production closure bounds for pure leaf productions in the Haskell grammar.
///
/// Includes all tokens and extras so lexical/extra queries are never pruned, while
/// allowing the engine to skip descending into pure terminal AST productions.
fn grammar() -> Vec<GrammarClosure> {
    let nodes = ryo_language::kinds!(@count Node);
    let lexical = KindRange {
        start: KindBits(nodes),
        end: KindBits(
            nodes
                .saturating_add(ryo_language::kinds!(@count Token))
                .saturating_add(ryo_language::kinds!(@count Extra)),
        ),
    };
    let node_bits = |node| types::kind_bits(Kind::Node(node));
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
        rows.push(WalkVocabulary::build_leaf_closure_row(
            node_bits(node),
            lexical,
        ));
    }
    rows.push(WalkVocabulary::build_closure_row(
        node_bits(Node::Module),
        &[Node::ModuleId],
        &[Node::ModuleId],
        node_bits,
        lexical,
    ));
    rows
}
