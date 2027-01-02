//! Python grammar vocabulary publication and static production closure.

use super::constants::PYTHON_OPERATORS;
use super::interface::SyntaxServicePort;
use super::types::{self, Kind};
use crate::domain::extras::types::Extra;
use crate::domain::labels::interface::LabelsServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::author::types::FixedNames;
use ryo_language::connection::concepts::vocabulary::schema::{
    BuiltGrammarClosure, MappedClosureRowSpec,
};
use ryo_language::connection::concepts::vocabulary::types::{KindRange, WalkVocabulary};
use ryo_language::{GrammarClosure, Instruments, KindBits, NameText, PointName};
use std::collections::BTreeSet;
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

/// Pure single-identifier leaf AST nodes owning only `Token::Name` and zero-width boundary tokens.
const SINGLE_NAME_LEAVES: &[Node] = &[
    Node::Name,
    Node::Pass,
    Node::Break,
    Node::Continue,
    Node::MatchSingleton,
];

/// Compound leaf AST nodes containing identifier/punctuation/trivia tokens but never parentheses.
const COMPOUND_LEAF_NODES: &[Node] = &[Node::Global, Node::Nonlocal, Node::Alias, Node::MatchStar];

/// Direct lexical kinds permitted inside `SINGLE_NAME_LEAVES` (including zero-width block/EOF tokens).
const NAME_LEAF_KINDS: &[Kind] = &[
    Kind::Token(Token::Name),
    Kind::Token(Token::Dedent),
    Kind::Token(Token::Endmarker),
    Kind::Token(Token::Comment),
    Kind::Token(Token::Nl),
    Kind::Token(Token::Newline),
    Kind::Token(Token::Semi),
    Kind::Extra(Extra::Whitespace),
];

/// Direct lexical kinds permitted inside `Extra::Identifier` (including `import a.b` and `from x import *`).
const IDENTIFIER_LEAF_KINDS: &[Kind] = &[
    Kind::Token(Token::Name),
    Kind::Token(Token::Dot),
    Kind::Token(Token::Star),
    Kind::Token(Token::Dedent),
    Kind::Token(Token::Endmarker),
    Kind::Token(Token::Comment),
    Kind::Token(Token::Nl),
    Kind::Token(Token::Newline),
    Kind::Extra(Extra::Whitespace),
];

/// Direct lexical kinds permitted inside `Extra::StringPart` and `Extra::BytesPart`.
const STRING_LEAF_KINDS: &[Kind] = &[
    Kind::Token(Token::String),
    Kind::Token(Token::Newline),
    Kind::Token(Token::Dedent),
    Kind::Token(Token::Endmarker),
];

/// Direct lexical/extra kinds permitted inside `COMPOUND_LEAF_NODES` (`global`/`nonlocal`/`alias`/`*x`).
const COMPOUND_LEAF_KINDS: &[Kind] = &[
    Kind::Token(Token::Name),
    Kind::Token(Token::Comma),
    Kind::Token(Token::Dot),
    Kind::Token(Token::Star),
    Kind::Token(Token::Semi),
    Kind::Token(Token::Dedent),
    Kind::Token(Token::Endmarker),
    Kind::Token(Token::Comment),
    Kind::Token(Token::Nl),
    Kind::Token(Token::Newline),
    Kind::Extra(Extra::Whitespace),
    Kind::Extra(Extra::Identifier),
];

/// Direct lexical/extra kinds permitted inside `Extra::IpyEscapeCommand`.
const IPY_LEAF_KINDS: &[Kind] = &[
    Kind::Token(Token::Errortoken),
    Kind::Token(Token::Dedent),
    Kind::Token(Token::Endmarker),
    Kind::Token(Token::Comment),
    Kind::Token(Token::Nl),
    Kind::Token(Token::Newline),
    Kind::Extra(Extra::Whitespace),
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

/// Empty kind-code range for leaf rows that enumerate exact permitted lexical kinds.
const EMPTY_KINDS: KindRange = KindRange {
    start: KindBits(0),
    end: KindBits(0),
};

/// Contiguous kind-code range covering every Python lexical token and extra kind.
const LEXICAL_KINDS: KindRange = ryo_language::kinds!(@lexical Node, Token, Extra);

/// Map one Python `Node` to its dense vocabulary `KindBits`.
#[inline]
const fn node_bits(node: Node) -> KindBits {
    types::kind_bits(Kind::Node(node))
}

/// Static production closure bounds for the Python grammar.
///
/// Includes all tokens and extras so lexical/extra queries are never pruned, while
/// bounding which AST `Node` kinds can appear inside leaves, imports, and expressions.
fn grammar() -> Vec<GrammarClosure> {
    let all_nodes: Vec<Node> = Node::iter().collect();
    let mut rows = Vec::with_capacity(all_nodes.len().saturating_add(Extra::iter().count()));
    let closure = |root: KindBits, children: &[Node], descendants: &[Node]| {
        closure_row(root, children, descendants, LEXICAL_KINDS)
    };
    for &node in SINGLE_NAME_LEAVES {
        rows.push(exact_leaf_row(node_bits(node), NAME_LEAF_KINDS));
    }
    for &node in COMPOUND_LEAF_NODES {
        rows.push(exact_leaf_row(node_bits(node), COMPOUND_LEAF_KINDS));
    }
    for node in [Node::Import, Node::ImportFrom] {
        rows.push(closure(node_bits(node), &[Node::Alias], &[Node::Alias]));
    }
    for &node in EXPR_NODES {
        if !matches!(node, Node::Name) {
            rows.push(closure(node_bits(node), EXPR_NODES, EXPR_NODES));
        }
    }
    for &node in EXPR_ONLY_WRAPPERS {
        rows.push(closure(node_bits(node), EXPR_NODES, EXPR_NODES));
    }

    let mut covered_nodes = BTreeSet::new();
    for row in &rows {
        covered_nodes.extend([row.root]);
    }
    for &node in &all_nodes {
        let root_bits = node_bits(node);
        if !covered_nodes.contains(&u16::from(root_bits)) {
            rows.push(closure(root_bits, &all_nodes, &all_nodes));
        }
    }
    rows.push(exact_leaf_row(
        types::kind_bits(Kind::Extra(Extra::Identifier)),
        IDENTIFIER_LEAF_KINDS,
    ));
    for extra in [Extra::StringPart, Extra::BytesPart] {
        rows.push(exact_leaf_row(
            types::kind_bits(Kind::Extra(extra)),
            STRING_LEAF_KINDS,
        ));
    }
    rows.push(exact_leaf_row(
        types::kind_bits(Kind::Extra(Extra::IpyEscapeCommand)),
        IPY_LEAF_KINDS,
    ));
    for extra in [
        Extra::Decorator,
        Extra::CallArguments,
        Extra::ParameterWithDefault,
        Extra::FStringPart,
        Extra::TStringPart,
    ] {
        rows.push(closure(
            types::kind_bits(Kind::Extra(extra)),
            EXPR_NODES,
            EXPR_NODES,
        ));
    }
    for extra in [
        Extra::TypeParams,
        Extra::ElifElseClause,
        Extra::PatternArguments,
        Extra::PatternKeyword,
    ] {
        rows.push(closure(
            types::kind_bits(Kind::Extra(extra)),
            &all_nodes,
            &all_nodes,
        ));
    }
    rows
}

/// Build one non-leaf grammar closure row from node slices and the shared lexical range.
fn closure_row(
    root: KindBits,
    children: &[Node],
    descendants: &[Node],
    lexical: KindRange,
) -> GrammarClosure {
    BuiltGrammarClosure::from(MappedClosureRowSpec {
        root,
        children,
        descendants,
        lexical,
        map_kind: node_bits,
    })
    .0
}

/// Build one exact leaf grammar closure row restricted to its permitted direct lexical kinds.
fn exact_leaf_row(root: KindBits, allowed: &[Kind]) -> GrammarClosure {
    BuiltGrammarClosure::from(MappedClosureRowSpec {
        root,
        children: allowed,
        descendants: allowed,
        lexical: EMPTY_KINDS,
        map_kind: types::kind_bits,
    })
    .0
}
