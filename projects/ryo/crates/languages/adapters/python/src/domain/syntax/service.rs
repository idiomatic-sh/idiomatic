//! Python grammar vocabulary publication and static production closure.

use super::constants::PYTHON_OPERATORS;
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

/// Publishes the Python grammar vocabulary and static production closure.
#[derive(Clone, Debug)]
pub(super) struct SyntaxService<I, L> {
    /// Worker measurement instruments.
    instruments: I,
    /// Ordered ASDL field-name vocabulary service.
    labels: L,
}

impl<I: Instruments, L: LabelsServicePort> SyntaxService<I, L> {
    /// Bind the instruments and field-name service once per provider.
    pub(super) const fn new(instruments: I, labels: L) -> Self {
        Self {
            instruments,
            labels,
        }
    }
}

impl<I: Instruments, L: LabelsServicePort> SyntaxServicePort for SyntaxService<I, L> {
    fn vocabulary(&self) -> WalkVocabulary {
        WalkVocabulary {
            grammar: grammar(),
            roots: vec![<&str>::from(Node::Module).into()],
            node_kinds: usize::from(ryo_language::kinds!(@count Node)).into(),
            kinds: kind_names(&self.instruments),
            fields: self.labels.names(),
            fixed: FixedNames(
                PYTHON_OPERATORS
                    .iter()
                    .copied()
                    .map(NameText::from)
                    .collect(),
            ),
        }
    }
}

/// Static production closure bounds for the Python grammar.
///
/// Includes all tokens and extras so lexical/extra queries are never pruned, while
/// bounding which AST `Node` kinds can appear inside leaves, imports, and expressions.
fn grammar() -> Vec<GrammarClosure> {
    let code = |node| u16::from(types::kind_bits(Kind::Node(node)));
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
    let mut rows = Vec::new();
    let mut closed = |root, children: &[Node], descendants: &[Node]| {
        rows.push(GrammarClosure {
            root: code(root),
            children: kinds(children),
            descendants: kinds(descendants),
        });
    };

    // Pure leaves (no AST `Node` children or descendants; only tokens/extras).
    for node in [
        Node::Name,
        Node::Pass,
        Node::Break,
        Node::Continue,
        Node::Global,
        Node::Nonlocal,
        Node::Alias,
        Node::MatchSingleton,
        Node::MatchStar,
    ] {
        closed(node, &[], &[]);
    }

    // Import statements only contain `Alias` nodes (and identifier extras).
    for node in [Node::Import, Node::ImportFrom] {
        closed(node, &[Node::Alias], &[Node::Alias]);
    }

    // Expressions, call arguments, lambda parameters, comprehensions, and type params
    // can never contain Python statements (`Stmt*`, `ClassDef`, `FunctionDef`, `Import*`, etc.).
    let expr_nodes: &[Node] = &[
        Node::BoolOp,
        Node::NamedExpr,
        Node::BinOp,
        Node::UnaryOp,
        Node::Lambda,
        Node::IfExp,
        Node::Dict,
        Node::Set,
        Node::ListComp,
        Node::SetComp,
        Node::DictComp,
        Node::GeneratorExp,
        Node::Await,
        Node::Yield,
        Node::YieldFrom,
        Node::Compare,
        Node::Call,
        Node::FormattedValue,
        Node::Interpolation,
        Node::JoinedStr,
        Node::TemplateStr,
        Node::Constant,
        Node::Attribute,
        Node::Subscript,
        Node::Starred,
        Node::Name,
        Node::List,
        Node::Tuple,
        Node::Slice,
        Node::Comprehension,
        Node::Arguments,
        Node::Arg,
        Node::Keyword,
    ];
    for &node in expr_nodes {
        if matches!(node, Node::Name) {
            continue;
        }
        closed(node, expr_nodes, expr_nodes);
    }

    // `Return`, `Delete`, `Assign`, `AugAssign`, `AnnAssign`, `Raise`, `Assert`, `Expr`,
    // `Withitem`, `TypeVar`, `ParamSpec`, `TypeVarTuple` only contain expression subtrees.
    for node in [
        Node::Return,
        Node::Delete,
        Node::Assign,
        Node::AugAssign,
        Node::AnnAssign,
        Node::Raise,
        Node::Assert,
        Node::Expr,
        Node::Withitem,
        Node::TypeVar,
        Node::ParamSpec,
        Node::TypeVarTuple,
    ] {
        closed(node, expr_nodes, expr_nodes);
    }

    rows
}
