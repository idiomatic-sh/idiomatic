//! The library's kinds mapped onto the language's, the standards' names: every node kind of `ruff_python_ast` onto the `CPython` `ast`
//! kind it stands for, or onto the closed list of the extras the standard lacks; every token kind of its lexer onto the name of
//! Python's `token` module, a keyword being a `NAME`.

use super::types::Strings;
use crate::domain::extras::types::Extra;
use crate::domain::model_names::constants::FIXED_TEXT;
use crate::domain::model_names::types::NameCode;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ruff_python_ast::token::TokenKind;
use ruff_python_ast::{AnyNodeRef, NodeKind as RuffNode};

/// A kind of node of the library's tree, and the kind of string an interpolation inside it is in.
pub(super) struct NodeSchema {
    /// The library's kind.
    kind: RuffNode,
    /// The innermost string open.
    strings: Strings,
}

/// A kind of token of the library's lexer.
pub(super) struct TokenSchema(TokenKind);

/// Maps Ruff module, statement, and pattern/part node kinds to Python `Kind`s.
fn stmt_and_part_kind(kind: RuffNode) -> Option<Kind> {
    const TABLE: &[(RuffNode, Kind)] = &[
        (RuffNode::ModModule, Kind::Node(Node::Module)),
        (RuffNode::ModExpression, Kind::Node(Node::Expression)),
        (RuffNode::StmtFunctionDef, Kind::Node(Node::FunctionDef)),
        (RuffNode::StmtClassDef, Kind::Node(Node::ClassDef)),
        (RuffNode::StmtReturn, Kind::Node(Node::Return)),
        (RuffNode::StmtDelete, Kind::Node(Node::Delete)),
        (RuffNode::StmtTypeAlias, Kind::Node(Node::TypeAlias)),
        (RuffNode::StmtAssign, Kind::Node(Node::Assign)),
        (RuffNode::StmtAugAssign, Kind::Node(Node::AugAssign)),
        (RuffNode::StmtAnnAssign, Kind::Node(Node::AnnAssign)),
        (RuffNode::StmtFor, Kind::Node(Node::For)),
        (RuffNode::StmtWhile, Kind::Node(Node::While)),
        (RuffNode::StmtIf, Kind::Node(Node::If)),
        (RuffNode::StmtWith, Kind::Node(Node::With)),
        (RuffNode::StmtMatch, Kind::Node(Node::Match)),
        (RuffNode::StmtRaise, Kind::Node(Node::Raise)),
        (RuffNode::StmtTry, Kind::Node(Node::Try)),
        (RuffNode::StmtAssert, Kind::Node(Node::Assert)),
        (RuffNode::StmtImport, Kind::Node(Node::Import)),
        (RuffNode::StmtImportFrom, Kind::Node(Node::ImportFrom)),
        (RuffNode::StmtGlobal, Kind::Node(Node::Global)),
        (RuffNode::StmtNonlocal, Kind::Node(Node::Nonlocal)),
        (RuffNode::StmtExpr, Kind::Node(Node::Expr)),
        (RuffNode::StmtPass, Kind::Node(Node::Pass)),
        (RuffNode::StmtBreak, Kind::Node(Node::Break)),
        (RuffNode::StmtContinue, Kind::Node(Node::Continue)),
        (
            RuffNode::StmtIpyEscapeCommand,
            Kind::Extra(Extra::IpyEscapeCommand),
        ),
        (
            RuffNode::ExprIpyEscapeCommand,
            Kind::Extra(Extra::IpyEscapeCommand),
        ),
        (
            RuffNode::ExceptHandlerExceptHandler,
            Kind::Node(Node::ExceptHandler),
        ),
        (RuffNode::PatternMatchValue, Kind::Node(Node::MatchValue)),
        (
            RuffNode::PatternMatchSingleton,
            Kind::Node(Node::MatchSingleton),
        ),
        (
            RuffNode::PatternMatchSequence,
            Kind::Node(Node::MatchSequence),
        ),
        (
            RuffNode::PatternMatchMapping,
            Kind::Node(Node::MatchMapping),
        ),
        (RuffNode::PatternMatchClass, Kind::Node(Node::MatchClass)),
        (RuffNode::PatternMatchStar, Kind::Node(Node::MatchStar)),
        (RuffNode::PatternMatchAs, Kind::Node(Node::MatchAs)),
        (RuffNode::PatternMatchOr, Kind::Node(Node::MatchOr)),
        (RuffNode::TypeParamTypeVar, Kind::Node(Node::TypeVar)),
        (
            RuffNode::TypeParamTypeVarTuple,
            Kind::Node(Node::TypeVarTuple),
        ),
        (RuffNode::TypeParamParamSpec, Kind::Node(Node::ParamSpec)),
        (
            RuffNode::PatternArguments,
            Kind::Extra(Extra::PatternArguments),
        ),
        (RuffNode::PatternKeyword, Kind::Extra(Extra::PatternKeyword)),
        (RuffNode::Comprehension, Kind::Node(Node::Comprehension)),
        (RuffNode::Arguments, Kind::Extra(Extra::CallArguments)),
        (RuffNode::Parameters, Kind::Node(Node::Arguments)),
        (RuffNode::Parameter, Kind::Node(Node::Arg)),
        (
            RuffNode::ParameterWithDefault,
            Kind::Extra(Extra::ParameterWithDefault),
        ),
        (RuffNode::Keyword, Kind::Node(Node::Keyword)),
        (RuffNode::Alias, Kind::Node(Node::Alias)),
        (RuffNode::WithItem, Kind::Node(Node::Withitem)),
        (RuffNode::MatchCase, Kind::Node(Node::MatchCase)),
        (RuffNode::Decorator, Kind::Extra(Extra::Decorator)),
        (RuffNode::ElifElseClause, Kind::Extra(Extra::ElifElseClause)),
        (RuffNode::TypeParams, Kind::Extra(Extra::TypeParams)),
        (RuffNode::FString, Kind::Extra(Extra::FStringPart)),
        (RuffNode::TString, Kind::Extra(Extra::TStringPart)),
        (RuffNode::StringLiteral, Kind::Extra(Extra::StringPart)),
        (RuffNode::BytesLiteral, Kind::Extra(Extra::BytesPart)),
        (RuffNode::Identifier, Kind::Extra(Extra::Identifier)),
    ];
    for &(entry_kind, mapped) in TABLE {
        if entry_kind == kind {
            return Some(mapped);
        }
    }
    None
}

/// Maps Ruff expression node kinds to Python `Kind`s.
fn expr_kind(kind: RuffNode, strings: Strings) -> Kind {
    const EXPR_TABLE: &[(RuffNode, Kind)] = &[
        (RuffNode::ExprBoolOp, Kind::Node(Node::BoolOp)),
        (RuffNode::ExprNamed, Kind::Node(Node::NamedExpr)),
        (RuffNode::ExprBinOp, Kind::Node(Node::BinOp)),
        (RuffNode::ExprUnaryOp, Kind::Node(Node::UnaryOp)),
        (RuffNode::ExprLambda, Kind::Node(Node::Lambda)),
        (RuffNode::ExprIf, Kind::Node(Node::IfExp)),
        (RuffNode::ExprDict, Kind::Node(Node::Dict)),
        (RuffNode::ExprSet, Kind::Node(Node::Set)),
        (RuffNode::ExprListComp, Kind::Node(Node::ListComp)),
        (RuffNode::ExprSetComp, Kind::Node(Node::SetComp)),
        (RuffNode::ExprDictComp, Kind::Node(Node::DictComp)),
        (RuffNode::ExprGenerator, Kind::Node(Node::GeneratorExp)),
        (RuffNode::ExprAwait, Kind::Node(Node::Await)),
        (RuffNode::ExprYield, Kind::Node(Node::Yield)),
        (RuffNode::ExprYieldFrom, Kind::Node(Node::YieldFrom)),
        (RuffNode::ExprCompare, Kind::Node(Node::Compare)),
        (RuffNode::ExprCall, Kind::Node(Node::Call)),
        (RuffNode::ExprFString, Kind::Node(Node::JoinedStr)),
        (
            RuffNode::InterpolatedStringFormatSpec,
            Kind::Node(Node::JoinedStr),
        ),
        (RuffNode::ExprTString, Kind::Node(Node::TemplateStr)),
        (RuffNode::ExprStringLiteral, Kind::Node(Node::Constant)),
        (RuffNode::ExprBytesLiteral, Kind::Node(Node::Constant)),
        (RuffNode::ExprNumberLiteral, Kind::Node(Node::Constant)),
        (RuffNode::ExprBooleanLiteral, Kind::Node(Node::Constant)),
        (RuffNode::ExprNoneLiteral, Kind::Node(Node::Constant)),
        (RuffNode::ExprEllipsisLiteral, Kind::Node(Node::Constant)),
        (
            RuffNode::InterpolatedStringLiteralElement,
            Kind::Node(Node::Constant),
        ),
        (RuffNode::ExprAttribute, Kind::Node(Node::Attribute)),
        (RuffNode::ExprSubscript, Kind::Node(Node::Subscript)),
        (RuffNode::ExprStarred, Kind::Node(Node::Starred)),
        (RuffNode::ExprName, Kind::Node(Node::Name)),
        (RuffNode::ExprList, Kind::Node(Node::List)),
        (RuffNode::ExprTuple, Kind::Node(Node::Tuple)),
        (RuffNode::ExprSlice, Kind::Node(Node::Slice)),
    ];
    if kind == RuffNode::InterpolatedElement {
        return match strings {
            Strings::Template => Kind::Node(Node::Interpolation),
            Strings::Formatted => Kind::Node(Node::FormattedValue),
        };
    }
    for &(entry_kind, mapped) in EXPR_TABLE {
        if entry_kind == kind {
            return mapped;
        }
    }
    Kind::Extra(Extra::IpyEscapeCommand)
}

impl From<NodeSchema> for Kind {
    fn from(schema: NodeSchema) -> Self {
        let NodeSchema { kind, strings } = schema;
        stmt_and_part_kind(kind).unwrap_or_else(|| expr_kind(kind, strings))
    }
}

/// Checks whether a Ruff token kind is mapped to Python's `NAME` token (identifiers and keywords).
const fn is_name_token(kind: TokenKind) -> ryo_language::Flag {
    if matches!(
        kind,
        TokenKind::Identifier
            | TokenKind::And
            | TokenKind::As
            | TokenKind::Assert
            | TokenKind::Async
            | TokenKind::Await
            | TokenKind::Break
            | TokenKind::Class
            | TokenKind::Continue
            | TokenKind::Def
            | TokenKind::Del
            | TokenKind::Elif
            | TokenKind::Else
            | TokenKind::Except
            | TokenKind::False
            | TokenKind::Finally
            | TokenKind::For
            | TokenKind::From
            | TokenKind::Global
            | TokenKind::If
            | TokenKind::Import
            | TokenKind::In
            | TokenKind::Is
            | TokenKind::Lambda
            | TokenKind::None
            | TokenKind::Nonlocal
            | TokenKind::Not
            | TokenKind::Or
            | TokenKind::Pass
            | TokenKind::Raise
            | TokenKind::Return
            | TokenKind::True
            | TokenKind::Try
            | TokenKind::While
            | TokenKind::With
            | TokenKind::Yield
            | TokenKind::Case
            | TokenKind::Lazy
            | TokenKind::Match
            | TokenKind::Type
    ) {
        ryo_language::Flag::Raised
    } else {
        ryo_language::Flag::Lowered
    }
}

/// Maps non-keyword Ruff token kinds onto Python `Token` kinds.
fn non_name_token(kind: TokenKind) -> Token {
    const TOKEN_TABLE: &[(TokenKind, Token)] = &[
        (TokenKind::Int, Token::Number),
        (TokenKind::Float, Token::Number),
        (TokenKind::Complex, Token::Number),
        (TokenKind::String, Token::String),
        (TokenKind::FStringStart, Token::FstringStart),
        (TokenKind::FStringMiddle, Token::FstringMiddle),
        (TokenKind::FStringEnd, Token::FstringEnd),
        (TokenKind::TStringStart, Token::TstringStart),
        (TokenKind::TStringMiddle, Token::TstringMiddle),
        (TokenKind::TStringEnd, Token::TstringEnd),
        (TokenKind::IpyEscapeCommand, Token::Errortoken),
        (TokenKind::Question, Token::Errortoken),
        (TokenKind::Unknown, Token::Errortoken),
        (TokenKind::Comment, Token::Comment),
        (TokenKind::Newline, Token::Newline),
        (TokenKind::NonLogicalNewline, Token::Nl),
        (TokenKind::Indent, Token::Indent),
        (TokenKind::Dedent, Token::Dedent),
        (TokenKind::EndOfFile, Token::Endmarker),
        (TokenKind::Exclamation, Token::Exclamation),
        (TokenKind::Lpar, Token::Lpar),
        (TokenKind::Rpar, Token::Rpar),
        (TokenKind::Lsqb, Token::Lsqb),
        (TokenKind::Rsqb, Token::Rsqb),
        (TokenKind::Colon, Token::Colon),
        (TokenKind::Comma, Token::Comma),
        (TokenKind::Semi, Token::Semi),
        (TokenKind::Plus, Token::Plus),
        (TokenKind::Minus, Token::Minus),
        (TokenKind::Star, Token::Star),
        (TokenKind::Slash, Token::Slash),
        (TokenKind::Vbar, Token::Vbar),
        (TokenKind::Amper, Token::Amper),
        (TokenKind::Less, Token::Less),
        (TokenKind::Greater, Token::Greater),
        (TokenKind::Equal, Token::Equal),
        (TokenKind::Dot, Token::Dot),
        (TokenKind::Percent, Token::Percent),
        (TokenKind::Lbrace, Token::Lbrace),
        (TokenKind::Rbrace, Token::Rbrace),
        (TokenKind::EqEqual, Token::Eqequal),
        (TokenKind::NotEqual, Token::Notequal),
        (TokenKind::LessEqual, Token::Lessequal),
        (TokenKind::GreaterEqual, Token::Greaterequal),
        (TokenKind::Tilde, Token::Tilde),
        (TokenKind::CircumFlex, Token::Circumflex),
        (TokenKind::LeftShift, Token::Leftshift),
        (TokenKind::RightShift, Token::Rightshift),
        (TokenKind::DoubleStar, Token::Doublestar),
        (TokenKind::DoubleStarEqual, Token::Doublestarequal),
        (TokenKind::PlusEqual, Token::Plusequal),
        (TokenKind::MinusEqual, Token::Minequal),
        (TokenKind::StarEqual, Token::Starequal),
        (TokenKind::SlashEqual, Token::Slashequal),
        (TokenKind::PercentEqual, Token::Percentequal),
        (TokenKind::AmperEqual, Token::Amperequal),
        (TokenKind::VbarEqual, Token::Vbarequal),
        (TokenKind::CircumflexEqual, Token::Circumflexequal),
        (TokenKind::LeftShiftEqual, Token::Leftshiftequal),
        (TokenKind::RightShiftEqual, Token::Rightshiftequal),
        (TokenKind::DoubleSlash, Token::Doubleslash),
        (TokenKind::DoubleSlashEqual, Token::Doubleslashequal),
        (TokenKind::ColonEqual, Token::Colonequal),
        (TokenKind::At, Token::At),
        (TokenKind::AtEqual, Token::Atequal),
        (TokenKind::Rarrow, Token::Rarrow),
        (TokenKind::Ellipsis, Token::Ellipsis),
    ];
    for &(entry_kind, mapped) in TOKEN_TABLE {
        if entry_kind == kind {
            return mapped;
        }
    }
    Token::Errortoken
}

/// The language's kind of a token of the library: a keyword is a `NAME`, as Python's tokenizer gives it.
impl From<TokenSchema> for Kind {
    fn from(schema: TokenSchema) -> Self {
        let kind = schema.0;
        if is_name_token(kind) == ryo_language::Flag::Raised {
            Kind::Token(Token::Name)
        } else {
            Kind::Token(non_name_token(kind))
        }
    }
}

/// The language's kind of a node of the library; an interpolation is the kind of the string it is in.
#[must_use = "caller maps Ruff node kinds onto Python Kind values"]
pub(super) fn node_kind(kind: RuffNode, strings: Strings) -> Kind {
    Kind::from(NodeSchema { kind, strings })
}

/// The language's kind of a concrete node, retaining async statement variants Ruff stores in a flag.
#[must_use = "caller maps concrete Ruff AST nodes onto Python Kind values"]
pub(super) fn concrete_node_kind(node: AnyNodeRef<'_>, strings: Strings) -> Kind {
    if let AnyNodeRef::StmtFunctionDef(statement) = node
        && statement.is_async
    {
        Kind::Node(Node::AsyncFunctionDef)
    } else if let AnyNodeRef::StmtFor(statement) = node
        && statement.is_async
    {
        Kind::Node(Node::AsyncFor)
    } else if let AnyNodeRef::StmtWith(statement) = node
        && statement.is_async
    {
        Kind::Node(Node::AsyncWith)
    } else {
        node_kind(node.kind(), strings)
    }
}

/// The language's kind of a token of the library.
#[must_use = "caller maps Ruff token kinds onto Python Token kinds"]
pub(super) fn token_kind(kind: TokenKind) -> Kind {
    Kind::from(TokenSchema(kind))
}

/// Returns a fixed name code when `kind` is a non-soft Python keyword.
#[must_use = "caller uses keyword codes to avoid interning fixed keyword spellings"]
pub(super) fn keyword_code(kind: TokenKind) -> Option<NameCode> {
    const NON_SOFT_KEYWORDS: &[TokenKind] = &[
        TokenKind::And,
        TokenKind::As,
        TokenKind::Assert,
        TokenKind::Async,
        TokenKind::Await,
        TokenKind::Break,
        TokenKind::Class,
        TokenKind::Continue,
        TokenKind::Def,
        TokenKind::Del,
        TokenKind::Elif,
        TokenKind::Else,
        TokenKind::Except,
        TokenKind::False,
        TokenKind::Finally,
        TokenKind::For,
        TokenKind::From,
        TokenKind::Global,
        TokenKind::If,
        TokenKind::Import,
        TokenKind::In,
        TokenKind::Is,
        TokenKind::Lambda,
        TokenKind::None,
        TokenKind::Nonlocal,
        TokenKind::Not,
        TokenKind::Or,
        TokenKind::Pass,
        TokenKind::Raise,
        TokenKind::Return,
        TokenKind::True,
        TokenKind::Try,
        TokenKind::While,
        TokenKind::With,
        TokenKind::Yield,
    ];
    NON_SOFT_KEYWORDS
        .iter()
        .position(|&entry| entry == kind)
        .map(|index| NameCode(FIXED_TEXT | u32::try_from(index).unwrap_or(0)))
}
