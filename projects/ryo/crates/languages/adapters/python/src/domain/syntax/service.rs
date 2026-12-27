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
use ryo_language::{GrammarClosure, Instruments, NameText, PointName};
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
        self.instruments
            .measure_leaf(PointName::from(module_path!()), || WalkVocabulary {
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
            })
    }
}

/// Pure AST leaf nodes containing only lexical tokens and extras.
const LEAF_NODES: &[Node] = &[
    Node::Name,
    Node::Pass,
    Node::Break,
    Node::Continue,
    Node::Global,
    Node::Nonlocal,
    Node::Alias,
    Node::MatchSingleton,
    Node::MatchStar,
];

/// Expression, argument, comprehension, and parameter nodes that cannot contain statements.
const EXPR_NODES: &[Node] = &[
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

/// Statement and type-parameter wrappers whose subtrees contain only expressions.
const EXPR_ONLY_WRAPPERS: &[Node] = &[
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
];

/// Encode `nodes` plus every lexical token and extra into raw vocabulary kind codes.
fn encode_kinds(nodes: &[Node]) -> Vec<u16> {
    nodes
        .iter()
        .copied()
        .map(Kind::Node)
        .chain(Token::iter().map(Kind::Token))
        .chain(Extra::iter().map(Kind::Extra))
        .map(|kind| u16::from(types::kind_bits(kind)))
        .collect()
}

/// Static production closure bounds for the Python grammar.
///
/// Includes all tokens and extras so lexical/extra queries are never pruned, while
/// bounding which AST `Node` kinds can appear inside leaves, imports, and expressions.
fn grammar() -> Vec<GrammarClosure> {
    let code = |node| u16::from(types::kind_bits(Kind::Node(node)));
    let mut rows = Vec::new();
    let mut closed = |root, children: &[Node], descendants: &[Node]| {
        rows.push(GrammarClosure {
            root: code(root),
            children: encode_kinds(children),
            descendants: encode_kinds(descendants),
        });
    };
    for &node in LEAF_NODES {
        closed(node, &[], &[]);
    }
    for node in [Node::Import, Node::ImportFrom] {
        closed(node, &[Node::Alias], &[Node::Alias]);
    }
    for &node in EXPR_NODES {
        if !matches!(node, Node::Name) {
            closed(node, EXPR_NODES, EXPR_NODES);
        }
    }
    for &node in EXPR_ONLY_WRAPPERS {
        closed(node, EXPR_NODES, EXPR_NODES);
    }

    let all_nodes: Vec<Node> = Node::iter().collect();
    let mut covered_nodes = std::collections::BTreeSet::new();
    for row in &rows {
        covered_nodes.extend([row.root]);
    }
    for &node in &all_nodes {
        let root_code = code(node);
        if !covered_nodes.contains(&root_code) {
            rows.push(GrammarClosure {
                root: root_code,
                children: encode_kinds(&all_nodes),
                descendants: encode_kinds(&all_nodes),
            });
        }
    }
    push_extra_closures(&all_nodes, &mut rows);
    rows
}

/// Append static production closure bounds for AST-bearing `Extra` kinds.
fn push_extra_closures(all_nodes: &[Node], rows: &mut Vec<GrammarClosure>) {
    let mut closed_extra = |extra: Extra, children: &[Node], descendants: &[Node]| {
        rows.push(GrammarClosure {
            root: u16::from(types::kind_bits(Kind::Extra(extra))),
            children: encode_kinds(children),
            descendants: encode_kinds(descendants),
        });
    };
    for extra in [
        Extra::Identifier,
        Extra::StringPart,
        Extra::BytesPart,
        Extra::IpyEscapeCommand,
    ] {
        closed_extra(extra, &[], &[]);
    }
    for extra in [
        Extra::Decorator,
        Extra::CallArguments,
        Extra::ParameterWithDefault,
        Extra::FStringPart,
        Extra::TStringPart,
    ] {
        closed_extra(extra, EXPR_NODES, EXPR_NODES);
    }
    for extra in [
        Extra::TypeParams,
        Extra::ElifElseClause,
        Extra::PatternArguments,
        Extra::PatternKeyword,
    ] {
        closed_extra(extra, all_nodes, all_nodes);
    }
}
