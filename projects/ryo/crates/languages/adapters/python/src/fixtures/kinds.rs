//! How each kind of the language's trees is shown: the source whose tree holds it, or the reason no relation reads it. The match
//! has no wildcard arm, so a kind the standards gain is a compile error until it is shown.
use super::contract::{KindName, KindSample, Sample, SampleText, Why};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{
    EXPRESSION, EXTRA, LITERAL_TOKEN, NEVER_GIVEN, NO_TYPE_COMMENTS, NOT_A_FILE, NOT_IN_A_MODULE,
    NOT_SPLIT, OPERATOR, PART, PATTERN, PUNCTUATION, STATEMENT, TRIVIA, UNREAD_TEXT,
};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;

/// Every kind, in the order of their numbers, with how the language shows it.
pub(super) fn shown() -> Vec<KindSample> {
    syntax_types::kinds()
        .map(|kind| KindSample {
            kind: KindName(format!("{kind:?}").into()),
            bits: syntax_types::kind_bits(kind),
            sample: sample(kind),
        })
        .collect()
}

/// Shown (read) `Node` kinds paired with minimal Python source snippets.
const READ_NODE_SAMPLES: &[(Node, Sample)] = &[
    (Node::Module, Sample::Node(SampleText(""))),
    (Node::FunctionDef, Sample::Node(SampleText("def f(): pass"))),
    (Node::ClassDef, Sample::Node(SampleText("class C: pass"))),
    (Node::Assign, Sample::Node(SampleText("a = \"x\""))),
    (Node::AnnAssign, Sample::Node(SampleText("a: int = 1"))),
    (Node::NamedExpr, Sample::Node(SampleText("(a := 1)"))),
    (Node::Lambda, Sample::Node(SampleText("lambda: 0"))),
    (Node::ListComp, Sample::Node(SampleText("[a for a in b]"))),
    (Node::SetComp, Sample::Node(SampleText("{a for a in b}"))),
    (
        Node::DictComp,
        Sample::Node(SampleText("{a: a for a in b}")),
    ),
    (
        Node::GeneratorExp,
        Sample::Node(SampleText("(a for a in b)")),
    ),
    (Node::Call, Sample::Node(SampleText("f()"))),
    (Node::JoinedStr, Sample::Node(SampleText("f'a'"))),
    (Node::TemplateStr, Sample::Node(SampleText("t'a'"))),
    (Node::Constant, Sample::Node(SampleText("'a'"))),
    (Node::Attribute, Sample::Node(SampleText("a.b"))),
    (Node::Name, Sample::Node(SampleText("a"))),
    (
        Node::MatchMapping,
        Sample::Node(SampleText("match x:\n    case {**y}:\n        pass\n")),
    ),
    (
        Node::MatchStar,
        Sample::Node(SampleText("match x:\n    case [*y]:\n        pass\n")),
    ),
    (
        Node::MatchAs,
        Sample::Node(SampleText("match x:\n    case y:\n        pass\n")),
    ),
    (
        Node::ExceptHandler,
        Sample::Node(SampleText("try:\n    pass\nexcept E as e:\n    pass\n")),
    ),
    (Node::Arg, Sample::Node(SampleText("def f(a): pass"))),
    (Node::Alias, Sample::Node(SampleText("import a"))),
    (Node::TypeVar, Sample::Node(SampleText("type A[T] = T"))),
    (Node::ParamSpec, Sample::Node(SampleText("type A[**P] = P"))),
    (
        Node::TypeVarTuple,
        Sample::Node(SampleText("type A[*T] = T")),
    ),
];

/// Looks up a read-node sample for `node`, or `None` when unread.
fn read_node_sample(node: Node) -> Option<Sample> {
    READ_NODE_SAMPLES
        .iter()
        .find_map(|&(kind, sample)| (kind == node).then_some(sample))
}

/// Checks whether `node` is an unread operator or expression-context node.
const fn is_operator_node(node: Node) -> bool {
    matches!(
        node,
        Node::Load
            | Node::Store
            | Node::Del
            | Node::And
            | Node::Or
            | Node::Add
            | Node::Sub
            | Node::Mult
            | Node::MatMult
            | Node::Div
            | Node::Mod
            | Node::Pow
            | Node::LShift
            | Node::RShift
            | Node::BitOr
            | Node::BitXor
            | Node::BitAnd
            | Node::FloorDiv
            | Node::Invert
            | Node::Not
            | Node::UAdd
            | Node::USub
            | Node::Eq
            | Node::NotEq
            | Node::Lt
            | Node::LtE
            | Node::Gt
            | Node::GtE
            | Node::Is
            | Node::IsNot
            | Node::In
            | Node::NotIn
    )
}

/// How the language shows a `Node` kind.
fn node_sample(node: Node) -> Sample {
    if let Some(shown) = read_node_sample(node) {
        return shown;
    }
    if is_operator_node(node) {
        return Sample::Unread(Why(OPERATOR));
    }
    if matches!(
        node,
        Node::Interactive | Node::Expression | Node::FunctionType
    ) {
        Sample::Unread(Why(NOT_A_FILE))
    } else if matches!(
        node,
        Node::AsyncFunctionDef | Node::AsyncFor | Node::AsyncWith | Node::TryStar
    ) {
        Sample::Unread(Why(NOT_SPLIT))
    } else if matches!(
        node,
        Node::Return
            | Node::Delete
            | Node::TypeAlias
            | Node::AugAssign
            | Node::For
            | Node::While
            | Node::If
            | Node::With
            | Node::Match
            | Node::Raise
            | Node::Try
            | Node::Assert
            | Node::Import
            | Node::ImportFrom
            | Node::Global
            | Node::Nonlocal
            | Node::Expr
            | Node::Pass
            | Node::Break
            | Node::Continue
    ) {
        Sample::Unread(Why(STATEMENT))
    } else if matches!(
        node,
        Node::BoolOp
            | Node::BinOp
            | Node::UnaryOp
            | Node::IfExp
            | Node::Dict
            | Node::Set
            | Node::Await
            | Node::Yield
            | Node::YieldFrom
            | Node::Compare
            | Node::FormattedValue
            | Node::Interpolation
            | Node::Subscript
            | Node::Starred
            | Node::List
            | Node::Tuple
            | Node::Slice
    ) {
        Sample::Unread(Why(EXPRESSION))
    } else if matches!(
        node,
        Node::MatchValue
            | Node::MatchSingleton
            | Node::MatchSequence
            | Node::MatchClass
            | Node::MatchOr
    ) {
        Sample::Unread(Why(PATTERN))
    } else if matches!(
        node,
        Node::Comprehension | Node::Arguments | Node::Keyword | Node::Withitem | Node::MatchCase
    ) {
        Sample::Unread(Why(PART))
    } else {
        Sample::Unread(Why(NO_TYPE_COMMENTS))
    }
}

/// How the language shows a `Token` kind.
const fn token_sample(token: Token) -> Sample {
    match token {
        Token::Comment => Sample::Token(SampleText("# a")),
        Token::Name
        | Token::Number
        | Token::String
        | Token::FstringStart
        | Token::FstringMiddle
        | Token::FstringEnd
        | Token::TstringStart
        | Token::TstringMiddle
        | Token::TstringEnd => Sample::Unread(Why(LITERAL_TOKEN)),
        Token::Newline | Token::Nl | Token::Indent | Token::Dedent | Token::Endmarker => {
            Sample::Unread(Why(TRIVIA))
        }
        Token::Errortoken => Sample::Unread(Why(UNREAD_TEXT)),
        Token::Op => Sample::Unread(Why(NEVER_GIVEN)),
        Token::Exclamation
        | Token::Lpar
        | Token::Rpar
        | Token::Lsqb
        | Token::Rsqb
        | Token::Colon
        | Token::Comma
        | Token::Semi
        | Token::Plus
        | Token::Minus
        | Token::Star
        | Token::Slash
        | Token::Vbar
        | Token::Amper
        | Token::Less
        | Token::Greater
        | Token::Equal
        | Token::Dot
        | Token::Percent
        | Token::Lbrace
        | Token::Rbrace
        | Token::Eqequal
        | Token::Notequal
        | Token::Lessequal
        | Token::Greaterequal
        | Token::Tilde
        | Token::Circumflex
        | Token::Leftshift
        | Token::Rightshift
        | Token::Doublestar
        | Token::Plusequal
        | Token::Minequal
        | Token::Starequal
        | Token::Slashequal
        | Token::Percentequal
        | Token::Amperequal
        | Token::Vbarequal
        | Token::Circumflexequal
        | Token::Leftshiftequal
        | Token::Rightshiftequal
        | Token::Doublestarequal
        | Token::Doubleslash
        | Token::Doubleslashequal
        | Token::At
        | Token::Atequal
        | Token::Rarrow
        | Token::Ellipsis
        | Token::Colonequal => Sample::Unread(Why(PUNCTUATION)),
    }
}

/// How the language shows an `Extra` kind.
const fn extra_sample(extra: Extra) -> Sample {
    match extra {
        Extra::Decorator => Sample::Node(SampleText("@d\ndef f(): pass")),
        Extra::Whitespace => Sample::Unread(Why(TRIVIA)),
        Extra::Identifier
        | Extra::ElifElseClause
        | Extra::CallArguments
        | Extra::ParameterWithDefault
        | Extra::TypeParams
        | Extra::PatternArguments
        | Extra::PatternKeyword
        | Extra::StringPart
        | Extra::BytesPart
        | Extra::FStringPart
        | Extra::TStringPart => Sample::Unread(Why(EXTRA)),
        Extra::IpyEscapeCommand => Sample::Unread(Why(NOT_IN_A_MODULE)),
    }
}

/// How the language shows a kind of its trees.
#[must_use = "caller verifies this kind against the language's fixtures"]
pub(crate) fn sample(kind: Kind) -> Sample {
    match kind {
        Kind::Node(node) => node_sample(node),
        Kind::Token(token) => token_sample(token),
        Kind::Extra(extra) => extra_sample(extra),
    }
}
