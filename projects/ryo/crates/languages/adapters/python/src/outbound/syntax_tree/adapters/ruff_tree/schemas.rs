//! Pure Python grammar mappings, O(k) Ruff direct children, node-scoped tokens, comments, and facts.

use super::constants::{STUB_EXTENSION, UNREADABLE_BYTE};
use super::types::{FactMiss, ParentNode, PyNode, StringContext};
use crate::domain::extras::types::Extra;
use crate::domain::labels::types::Field;
use crate::domain::node::interface::NodeIndexServicePort;
use crate::domain::node::types::{ChildFields, Placed};
use crate::domain::node_fields::interface::NodeFieldsServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use crate::settings::{PythonTargetVersion, Settings};
use ruff_python_ast::token::{Token as RuffToken, TokenKind};
use ruff_python_ast::visitor::source_order::{SourceOrderVisitor, TraversalSignal};
use ruff_python_ast::{
    AnyNodeRef, BoolOp, CmpOp, NodeKind as RuffNode, Number, Operator, PySourceType, PythonVersion,
    UnaryOp,
};
use ruff_python_parser::ParseOptions;
use ruff_text_size::Ranged as _;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::schema::{
    OperatorTag, SyntaxToken, TokenSignificance,
};
use ryo_language::{ByteSpan, Flag, NameText, Offset, SyntaxProperty};
use std::borrow::Cow;
use unicode_normalization::UnicodeNormalization as _;

/// Normalize a Python identifier to NFKC per PEP 3131, borrowing ASCII directly.
pub(super) fn nfkc_ident(name: &str) -> Cow<'_, str> {
    if name.is_ascii() {
        Cow::Borrowed(name)
    } else {
        Cow::Owned(name.nfkc().collect())
    }
}

/// Map Python file name and provider settings onto Ruff `ParseOptions`.
pub(super) fn parse_options(file: NameText<'_>, settings: Settings) -> ParseOptions {
    let source_type = if file.0.as_bytes().ends_with(STUB_EXTENSION.as_bytes()) {
        PySourceType::Stub
    } else {
        PySourceType::Python
    };
    let version = match settings.target_version() {
        PythonTargetVersion::Py37 => PythonVersion::PY37,
        PythonTargetVersion::Py38 => PythonVersion::PY38,
        PythonTargetVersion::Py39 => PythonVersion::PY39,
        PythonTargetVersion::Py310 => PythonVersion::PY310,
        PythonTargetVersion::Py311 => PythonVersion::PY311,
        PythonTargetVersion::Py312 => PythonVersion::PY312,
        PythonTargetVersion::Py313 => PythonVersion::PY313,
        PythonTargetVersion::Py314 => PythonVersion::PY314,
        PythonTargetVersion::Py315 => PythonVersion::PY315,
        PythonTargetVersion::Latest => PythonVersion::latest(),
    };
    ParseOptions::from(source_type).with_target_version(version)
}

/// Borrow valid UTF-8 source or replace invalid bytes 1-for-1 preserving byte offsets.
pub(super) fn readable(source: ByteSlice<'_>) -> Cow<'_, str> {
    let bytes = <&[u8]>::from(source);
    if let Ok(text) = std::str::from_utf8(bytes) {
        return Cow::Borrowed(text);
    }
    let mut repaired = String::with_capacity(bytes.len());
    for chunk in bytes.utf8_chunks() {
        repaired.push_str(chunk.valid());
        for _ in 0..chunk.invalid().len() {
            repaired.push(UNREADABLE_BYTE);
        }
    }
    Cow::Owned(repaired)
}

/// Map a Ruff AST node into Ryo's Python `Kind` vocabulary, preserving async statement forms.
pub(super) fn node_kind(node: AnyNodeRef<'_>, strings: StringContext) -> Kind {
    if let AnyNodeRef::StmtFunctionDef(stmt) = node
        && stmt.is_async
    {
        return Kind::Node(Node::AsyncFunctionDef);
    }
    if let AnyNodeRef::StmtFor(stmt) = node
        && stmt.is_async
    {
        return Kind::Node(Node::AsyncFor);
    }
    if let AnyNodeRef::StmtWith(stmt) = node
        && stmt.is_async
    {
        return Kind::Node(Node::AsyncWith);
    }
    map_ruff_node(node.kind(), strings)
}

/// Exhaustively map `ruff_python_ast::NodeKind` into Ryo's Python `Kind` vocabulary.
pub(super) const fn map_ruff_node(kind: RuffNode, strings: StringContext) -> Kind {
    match kind {
        RuffNode::ModModule => Kind::Node(Node::Module),
        RuffNode::ModExpression => Kind::Node(Node::Expression),
        RuffNode::StmtFunctionDef => Kind::Node(Node::FunctionDef),
        RuffNode::StmtClassDef => Kind::Node(Node::ClassDef),
        RuffNode::StmtReturn => Kind::Node(Node::Return),
        RuffNode::StmtDelete => Kind::Node(Node::Delete),
        RuffNode::StmtTypeAlias => Kind::Node(Node::TypeAlias),
        RuffNode::StmtAssign => Kind::Node(Node::Assign),
        RuffNode::StmtAugAssign => Kind::Node(Node::AugAssign),
        RuffNode::StmtAnnAssign => Kind::Node(Node::AnnAssign),
        RuffNode::StmtFor => Kind::Node(Node::For),
        RuffNode::StmtWhile => Kind::Node(Node::While),
        RuffNode::StmtIf => Kind::Node(Node::If),
        RuffNode::StmtWith => Kind::Node(Node::With),
        RuffNode::StmtMatch => Kind::Node(Node::Match),
        RuffNode::StmtRaise => Kind::Node(Node::Raise),
        RuffNode::StmtTry => Kind::Node(Node::Try),
        RuffNode::StmtAssert => Kind::Node(Node::Assert),
        RuffNode::StmtImport => Kind::Node(Node::Import),
        RuffNode::StmtImportFrom => Kind::Node(Node::ImportFrom),
        RuffNode::StmtGlobal => Kind::Node(Node::Global),
        RuffNode::StmtNonlocal => Kind::Node(Node::Nonlocal),
        RuffNode::StmtExpr => Kind::Node(Node::Expr),
        RuffNode::StmtPass => Kind::Node(Node::Pass),
        RuffNode::StmtBreak => Kind::Node(Node::Break),
        RuffNode::StmtContinue => Kind::Node(Node::Continue),
        RuffNode::StmtIpyEscapeCommand | RuffNode::ExprIpyEscapeCommand => {
            Kind::Extra(Extra::IpyEscapeCommand)
        }
        RuffNode::ExceptHandlerExceptHandler => Kind::Node(Node::ExceptHandler),
        RuffNode::PatternMatchValue => Kind::Node(Node::MatchValue),
        RuffNode::PatternMatchSingleton => Kind::Node(Node::MatchSingleton),
        RuffNode::PatternMatchSequence => Kind::Node(Node::MatchSequence),
        RuffNode::PatternMatchMapping => Kind::Node(Node::MatchMapping),
        RuffNode::PatternMatchClass => Kind::Node(Node::MatchClass),
        RuffNode::PatternMatchStar => Kind::Node(Node::MatchStar),
        RuffNode::PatternMatchAs => Kind::Node(Node::MatchAs),
        RuffNode::PatternMatchOr => Kind::Node(Node::MatchOr),
        RuffNode::TypeParamTypeVar => Kind::Node(Node::TypeVar),
        RuffNode::TypeParamTypeVarTuple => Kind::Node(Node::TypeVarTuple),
        RuffNode::TypeParamParamSpec => Kind::Node(Node::ParamSpec),
        RuffNode::PatternArguments => Kind::Extra(Extra::PatternArguments),
        RuffNode::PatternKeyword => Kind::Extra(Extra::PatternKeyword),
        RuffNode::Comprehension => Kind::Node(Node::Comprehension),
        RuffNode::Arguments => Kind::Extra(Extra::CallArguments),
        RuffNode::Parameters => Kind::Node(Node::Arguments),
        RuffNode::Parameter => Kind::Node(Node::Arg),
        RuffNode::ParameterWithDefault => Kind::Extra(Extra::ParameterWithDefault),
        RuffNode::Keyword => Kind::Node(Node::Keyword),
        RuffNode::Alias => Kind::Node(Node::Alias),
        RuffNode::WithItem => Kind::Node(Node::Withitem),
        RuffNode::MatchCase => Kind::Node(Node::MatchCase),
        RuffNode::Decorator => Kind::Extra(Extra::Decorator),
        RuffNode::ElifElseClause => Kind::Extra(Extra::ElifElseClause),
        RuffNode::TypeParams => Kind::Extra(Extra::TypeParams),
        RuffNode::FString => Kind::Extra(Extra::FStringPart),
        RuffNode::TString => Kind::Extra(Extra::TStringPart),
        RuffNode::StringLiteral => Kind::Extra(Extra::StringPart),
        RuffNode::BytesLiteral => Kind::Extra(Extra::BytesPart),
        RuffNode::Identifier => Kind::Extra(Extra::Identifier),
        RuffNode::ExprBoolOp
        | RuffNode::ExprNamed
        | RuffNode::ExprBinOp
        | RuffNode::ExprUnaryOp
        | RuffNode::ExprLambda
        | RuffNode::ExprIf
        | RuffNode::ExprDict
        | RuffNode::ExprSet
        | RuffNode::ExprListComp
        | RuffNode::ExprSetComp
        | RuffNode::ExprDictComp
        | RuffNode::ExprGenerator
        | RuffNode::ExprAwait
        | RuffNode::ExprYield
        | RuffNode::ExprYieldFrom
        | RuffNode::ExprCompare
        | RuffNode::ExprCall
        | RuffNode::ExprFString
        | RuffNode::InterpolatedStringFormatSpec
        | RuffNode::ExprTString
        | RuffNode::ExprStringLiteral
        | RuffNode::ExprBytesLiteral
        | RuffNode::ExprNumberLiteral
        | RuffNode::ExprBooleanLiteral
        | RuffNode::ExprNoneLiteral
        | RuffNode::ExprEllipsisLiteral
        | RuffNode::InterpolatedStringLiteralElement
        | RuffNode::InterpolatedElement
        | RuffNode::ExprAttribute
        | RuffNode::ExprSubscript
        | RuffNode::ExprStarred
        | RuffNode::ExprName
        | RuffNode::ExprList
        | RuffNode::ExprTuple
        | RuffNode::ExprSlice => map_expr_node(kind, strings),
    }
}

/// Map Python expression `RuffNode` variants onto Ryo `Kind`.
const fn map_expr_node(kind: RuffNode, strings: StringContext) -> Kind {
    match kind {
        RuffNode::ExprBoolOp => Kind::Node(Node::BoolOp),
        RuffNode::ExprNamed => Kind::Node(Node::NamedExpr),
        RuffNode::ExprBinOp => Kind::Node(Node::BinOp),
        RuffNode::ExprUnaryOp => Kind::Node(Node::UnaryOp),
        RuffNode::ExprLambda => Kind::Node(Node::Lambda),
        RuffNode::ExprIf => Kind::Node(Node::IfExp),
        RuffNode::ExprDict => Kind::Node(Node::Dict),
        RuffNode::ExprSet => Kind::Node(Node::Set),
        RuffNode::ExprListComp => Kind::Node(Node::ListComp),
        RuffNode::ExprSetComp => Kind::Node(Node::SetComp),
        RuffNode::ExprDictComp => Kind::Node(Node::DictComp),
        RuffNode::ExprGenerator => Kind::Node(Node::GeneratorExp),
        RuffNode::ExprAwait => Kind::Node(Node::Await),
        RuffNode::ExprYield => Kind::Node(Node::Yield),
        RuffNode::ExprYieldFrom => Kind::Node(Node::YieldFrom),
        RuffNode::ExprCompare => Kind::Node(Node::Compare),
        RuffNode::ExprCall => Kind::Node(Node::Call),
        RuffNode::ExprFString | RuffNode::InterpolatedStringFormatSpec => {
            Kind::Node(Node::JoinedStr)
        }
        RuffNode::ExprTString => Kind::Node(Node::TemplateStr),
        RuffNode::ExprStringLiteral
        | RuffNode::ExprBytesLiteral
        | RuffNode::ExprNumberLiteral
        | RuffNode::ExprBooleanLiteral
        | RuffNode::ExprNoneLiteral
        | RuffNode::ExprEllipsisLiteral
        | RuffNode::InterpolatedStringLiteralElement => Kind::Node(Node::Constant),
        RuffNode::InterpolatedElement => match strings {
            StringContext::Template => Kind::Node(Node::Interpolation),
            StringContext::Formatted => Kind::Node(Node::FormattedValue),
        },
        RuffNode::ExprAttribute => Kind::Node(Node::Attribute),
        RuffNode::ExprSubscript => Kind::Node(Node::Subscript),
        RuffNode::ExprStarred => Kind::Node(Node::Starred),
        RuffNode::ExprName => Kind::Node(Node::Name),
        RuffNode::ExprList => Kind::Node(Node::List),
        RuffNode::ExprTuple => Kind::Node(Node::Tuple),
        RuffNode::ExprSlice => Kind::Node(Node::Slice),
        RuffNode::ModModule
        | RuffNode::ModExpression
        | RuffNode::StmtFunctionDef
        | RuffNode::StmtClassDef
        | RuffNode::StmtReturn
        | RuffNode::StmtDelete
        | RuffNode::StmtTypeAlias
        | RuffNode::StmtAssign
        | RuffNode::StmtAugAssign
        | RuffNode::StmtAnnAssign
        | RuffNode::StmtFor
        | RuffNode::StmtWhile
        | RuffNode::StmtIf
        | RuffNode::StmtWith
        | RuffNode::StmtMatch
        | RuffNode::StmtRaise
        | RuffNode::StmtTry
        | RuffNode::StmtAssert
        | RuffNode::StmtImport
        | RuffNode::StmtImportFrom
        | RuffNode::StmtGlobal
        | RuffNode::StmtNonlocal
        | RuffNode::StmtExpr
        | RuffNode::StmtPass
        | RuffNode::StmtBreak
        | RuffNode::StmtContinue
        | RuffNode::StmtIpyEscapeCommand
        | RuffNode::ExprIpyEscapeCommand
        | RuffNode::ExceptHandlerExceptHandler
        | RuffNode::PatternMatchValue
        | RuffNode::PatternMatchSingleton
        | RuffNode::PatternMatchSequence
        | RuffNode::PatternMatchMapping
        | RuffNode::PatternMatchClass
        | RuffNode::PatternMatchStar
        | RuffNode::PatternMatchAs
        | RuffNode::PatternMatchOr
        | RuffNode::TypeParamTypeVar
        | RuffNode::TypeParamTypeVarTuple
        | RuffNode::TypeParamParamSpec
        | RuffNode::PatternArguments
        | RuffNode::PatternKeyword
        | RuffNode::Comprehension
        | RuffNode::Arguments
        | RuffNode::Parameters
        | RuffNode::Parameter
        | RuffNode::ParameterWithDefault
        | RuffNode::Keyword
        | RuffNode::Alias
        | RuffNode::WithItem
        | RuffNode::MatchCase
        | RuffNode::Decorator
        | RuffNode::ElifElseClause
        | RuffNode::TypeParams
        | RuffNode::FString
        | RuffNode::TString
        | RuffNode::StringLiteral
        | RuffNode::BytesLiteral
        | RuffNode::Identifier => Kind::Extra(Extra::IpyEscapeCommand),
    }
}

/// Whether a Ruff token kind maps to Python's `NAME` token.
const fn is_name_token(kind: TokenKind) -> Flag {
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
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Exhaustively map `ruff_python_ast::token::TokenKind` into Ryo's Python `Kind` vocabulary.
pub(super) fn token_kind(kind: TokenKind) -> Kind {
    if matches!(is_name_token(kind), Flag::Raised) {
        return Kind::Token(Token::Name);
    }
    Kind::Token(non_name_token(kind))
}

/// Map non-name Ruff token kinds onto Ryo Python `Token`.
fn non_name_token(kind: TokenKind) -> Token {
    const TABLE: &[(TokenKind, Token)] = &[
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
    for &(entry_kind, mapped) in TABLE {
        if entry_kind == kind {
            return mapped;
        }
    }
    Token::Errortoken
}

/// Extract O(1) operator tag directly from operator-bearing Python AST nodes.
pub(super) fn operator_tag(node: AnyNodeRef<'_>) -> OperatorTag {
    let token = if let AnyNodeRef::ExprBinOp(expr) = node {
        binary_operator_token(expr.op)
    } else if let AnyNodeRef::StmtAugAssign(stmt) = node {
        aug_operator_token(stmt.op)
    } else if let AnyNodeRef::ExprUnaryOp(expr) = node {
        match expr.op {
            UnaryOp::Invert => Token::Tilde,
            UnaryOp::Not => Token::Name,
            UnaryOp::UAdd => Token::Plus,
            UnaryOp::USub => Token::Minus,
        }
    } else if let AnyNodeRef::ExprBoolOp(expr) = node {
        match expr.op {
            BoolOp::And | BoolOp::Or => Token::Name,
        }
    } else if let AnyNodeRef::ExprCompare(expr) = node {
        match expr.ops.first().copied() {
            Some(CmpOp::Eq) => Token::Eqequal,
            Some(CmpOp::NotEq) => Token::Notequal,
            Some(CmpOp::Lt) => Token::Less,
            Some(CmpOp::LtE) => Token::Lessequal,
            Some(CmpOp::Gt) => Token::Greater,
            Some(CmpOp::GtE) => Token::Greaterequal,
            Some(CmpOp::Is | CmpOp::IsNot | CmpOp::In | CmpOp::NotIn) => Token::Name,
            None => return OperatorTag::Absent,
        }
    } else {
        return OperatorTag::Absent;
    };
    OperatorTag::Kind(syntax_types::kind_bits(Kind::Token(token)))
}

/// Extract direct operator token metadata in O(log N) directly from native Ruff AST + token slice.
pub(super) fn node_operator(
    node: AnyNodeRef<'_>,
    tokens: &[RuffToken],
) -> ryo_language::walk::concepts::syntax_tree::schema::NodeOperator {
    let OperatorTag::Kind(kind) = operator_tag(node) else {
        return ryo_language::walk::concepts::syntax_tree::schema::NodeOperator::Absent;
    };
    let (lo, hi) = if let AnyNodeRef::ExprBinOp(expr) = node {
        (expr.left.end().to_u32(), expr.right.start().to_u32())
    } else if let AnyNodeRef::StmtAugAssign(stmt) = node {
        (stmt.target.end().to_u32(), stmt.value.start().to_u32())
    } else if let AnyNodeRef::ExprUnaryOp(expr) = node {
        (expr.start().to_u32(), expr.operand.start().to_u32())
    } else if let AnyNodeRef::ExprBoolOp(expr) = node {
        let Some((first, second)) = expr.values.first().zip(expr.values.get(1)) else {
            return ryo_language::walk::concepts::syntax_tree::schema::NodeOperator::Absent;
        };
        (first.end().to_u32(), second.start().to_u32())
    } else if let AnyNodeRef::ExprCompare(expr) = node {
        let Some((left, first_cmp)) = expr.operands.first().zip(expr.operands.get(1)) else {
            return ryo_language::walk::concepts::syntax_tree::schema::NodeOperator::Absent;
        };
        (left.end().to_u32(), first_cmp.start().to_u32())
    } else {
        return ryo_language::walk::concepts::syntax_tree::schema::NodeOperator::Absent;
    };
    let idx = tokens.partition_point(|tok| tok.start().to_u32() < lo);
    for tok in tokens.get(idx..).unwrap_or_default() {
        let t_start = tok.start().to_u32();
        let t_end = tok.end().to_u32();
        if t_start >= hi {
            break;
        }
        if t_end <= hi
            && !matches!(
                tok.kind(),
                TokenKind::NonLogicalNewline
                    | TokenKind::Comment
                    | TokenKind::Lpar
                    | TokenKind::Rpar
            )
        {
            return ryo_language::walk::concepts::syntax_tree::schema::NodeOperator::Present {
                kind,
                field: ryo_language::FieldCode::NO_FIELD,
                span: ByteSpan { start: Offset::from(t_start), end: Offset::from(t_end) },
            };
        }
    }
    ryo_language::walk::concepts::syntax_tree::schema::NodeOperator::Absent
}

/// Map a Python binary operator enum onto its token kind.
const fn binary_operator_token(op: Operator) -> Token {
    match op {
        Operator::Add => Token::Plus,
        Operator::Sub => Token::Minus,
        Operator::Mult => Token::Star,
        Operator::MatMult => Token::At,
        Operator::Div => Token::Slash,
        Operator::Mod => Token::Percent,
        Operator::Pow => Token::Doublestar,
        Operator::LShift => Token::Leftshift,
        Operator::RShift => Token::Rightshift,
        Operator::BitOr => Token::Vbar,
        Operator::BitXor => Token::Circumflex,
        Operator::BitAnd => Token::Amper,
        Operator::FloorDiv => Token::Doubleslash,
    }
}

/// Map a Python augmented-assignment operator enum onto its token kind.
const fn aug_operator_token(op: Operator) -> Token {
    match op {
        Operator::Add => Token::Plusequal,
        Operator::Sub => Token::Minequal,
        Operator::Mult => Token::Starequal,
        Operator::MatMult => Token::Atequal,
        Operator::Div => Token::Slashequal,
        Operator::Mod => Token::Percentequal,
        Operator::Pow => Token::Doublestarequal,
        Operator::LShift => Token::Leftshiftequal,
        Operator::RShift => Token::Rightshiftequal,
        Operator::BitOr => Token::Vbarequal,
        Operator::BitXor => Token::Circumflexequal,
        Operator::BitAnd => Token::Amperequal,
        Operator::FloorDiv => Token::Doubleslashequal,
    }
}

/// Direct-child-only `SourceOrderVisitor` using Ruff's own `TraversalSignal::Skip`.
struct DirectChildren<'ast, 'out> {
    /// Output slice of direct child AST references in exact source order.
    out: &'out mut Vec<AnyNodeRef<'ast>>,
}

impl<'ast> SourceOrderVisitor<'ast> for DirectChildren<'ast, '_> {
    fn enter_node(&mut self, node: AnyNodeRef<'ast>) -> TraversalSignal {
        self.out.push(node);
        TraversalSignal::Skip
    }
}

/// Append direct child productions of `parent` in exact source order with ASDL field roles.
pub(super) fn push_children<'ast>(
    fields: &impl NodeFieldsServicePort,
    nodes: &impl NodeIndexServicePort,
    parent: PyNode<'ast>,
    out: &mut Vec<PyNode<'ast>>,
) {
    push_children_filtered::<false>(fields, nodes, parent, ryo_language::FieldCode::NO_FIELD, out);
}

pub(super) fn push_field_children<'ast>(
    fields: &impl NodeFieldsServicePort,
    nodes: &impl NodeIndexServicePort,
    parent: PyNode<'ast>,
    wanted: ryo_language::FieldCode,
    out: &mut Vec<PyNode<'ast>>,
) {
    push_children_filtered::<true>(fields, nodes, parent, wanted, out);
}

fn push_children_filtered<'ast, const FILTERED: bool>(
    fields: &impl NodeFieldsServicePort,
    nodes: &impl NodeIndexServicePort,
    parent: PyNode<'ast>,
    wanted: ryo_language::FieldCode,
    out: &mut Vec<PyNode<'ast>>,
) {
    let child_strings = if parent.ast.kind() == RuffNode::ExprFString {
        StringContext::Formatted
    } else if parent.ast.kind() == RuffNode::ExprTString {
        StringContext::Template
    } else {
        parent.strings
    };

    if let AnyNodeRef::InterpolatedElement(element) = parent.ast {
        let val_code = nodes.field_code(Field::Value);
        if !FILTERED || val_code == wanted {
            out.push(PyNode {
                ast: AnyNodeRef::from(element.expression.as_ref()),
                parent: ParentNode::Node(parent.ast),
                field: Field::Value,
                field_code: val_code,
                strings: child_strings,
            });
        }
        if let Some(spec) = &element.format_spec {
            let spec_code = nodes.field_code(Field::FormatSpec);
            if !FILTERED || spec_code == wanted {
                out.push(PyNode {
                    ast: AnyNodeRef::InterpolatedStringFormatSpec(spec.as_ref()),
                    parent: ParentNode::Node(parent.ast),
                    field: Field::FormatSpec,
                    field_code: spec_code,
                    strings: child_strings,
                });
            }
        }
        return;
    }

    let mut raw_children = Vec::new();
    let mut collector = DirectChildren {
        out: &mut raw_children,
    };
    parent.ast.visit_source_order(&mut collector);

    let mut named = ChildFields::default();
    let placed = Placed {
        node: parent.ast,
        field: parent.field,
        parent: match parent.parent {
            ParentNode::Root => None,
            ParentNode::Node(node) => Some(node),
        },
    };
    fields.child_fields(placed, &mut named);

    let mut used = vec![Flag::Lowered; named.len()];
    for child in raw_children {
        let mut field = Field::None;
        for (idx, entry) in named.iter().enumerate() {
            if used.get(idx) == Some(&Flag::Lowered)
                && entry.child.range() == child.range()
                && entry.child.kind() == child.kind()
            {
                if let Some(slot) = used.get_mut(idx) {
                    *slot = Flag::Raised;
                }
                field = entry.field;
                break;
            }
        }
        let field_code = nodes.field_code(field);
        if !FILTERED || field_code == wanted {
            out.push(PyNode {
                ast: child,
                parent: ParentNode::Node(parent.ast),
                field,
                field_code,
                strings: child_strings,
            });
        }
    }
}

/// Emit a trivia whitespace gap `cursor..limit` when `cursor < limit`.
fn push_whitespace_gap(cursor: u32, limit: u32, out: &mut Vec<SyntaxToken>) {
    if cursor < limit {
        out.push(SyntaxToken {
            kind: syntax_types::kind_bits(Kind::Extra(Extra::Whitespace)),
            field: ryo_language::FieldCode::NO_FIELD,
            span: ByteSpan {
                start: Offset::from(cursor),
                end: Offset::from(limit),
            },
            significance: TokenSignificance::Trivia,
        });
    }
}

/// Append direct tokens and trivia owned by `parent` (excluding tokens inside direct child nodes).
pub(super) fn push_node_tokens(
    fields: &impl NodeFieldsServicePort,
    nodes: &impl NodeIndexServicePort,
    parent: PyNode<'_>,
    tokens: &[RuffToken],
    span: ByteSpan,
    out: &mut Vec<SyntaxToken>,
) {
    let start = u32::from(span.start);
    let end = u32::from(span.end);
    let mut children = Vec::new();
    push_children(fields, nodes, parent, &mut children);
    let mut child_spans: Vec<(u32, u32)> = children
        .into_iter()
        .map(|child| (child.ast.start().to_u32(), child.ast.end().to_u32()))
        .filter(|(lo, hi)| lo < hi)
        .collect();
    child_spans.sort_unstable_by_key(|&(lo, _)| lo);
    let mut child_idx = 0_usize;

    let lo = tokens.partition_point(|tok| tok.start().to_u32() < start);
    let tok_slice = tokens.get(lo..).unwrap_or_default();
    let mut tok_idx = 0_usize;
    let mut cursor = start;

    while let Some(tok) = tok_slice.get(tok_idx) {
        let tok_start = tok.start().to_u32();
        let tok_end = tok.end().to_u32();
        if tok_start > end || (tok_start == end && tok_end > end) {
            break;
        }
        if tok_end > end {
            tok_idx += 1;
            continue;
        }
        while let Some(&(child_start, child_end)) = child_spans.get(child_idx) {
            if child_end <= tok_start {
                push_whitespace_gap(cursor, child_start, out);
                cursor = cursor.max(child_end);
                child_idx += 1;
            } else {
                break;
            }
        }
        if let Some(&(child_start, child_end)) = child_spans.get(child_idx)
            && tok_start >= child_start
            && tok_end <= child_end
        {
            push_whitespace_gap(cursor, child_start, out);
            cursor = cursor.max(child_end);
            tok_idx += tok_slice
                .get(tok_idx..)
                .unwrap_or_default()
                .partition_point(|next| next.start().to_u32() < cursor);
            continue;
        }
        tok_idx += 1;
        push_whitespace_gap(cursor, tok_start, out);
        let kind = token_kind(tok.kind());
        let significance = if matches!(
            tok.kind(),
            TokenKind::Comment | TokenKind::NonLogicalNewline
        ) {
            TokenSignificance::Trivia
        } else {
            TokenSignificance::Significant
        };
        out.push(SyntaxToken {
            kind: syntax_types::kind_bits(kind),
            field: ryo_language::FieldCode::NO_FIELD,
            span: ByteSpan {
                start: Offset::from(tok_start),
                end: Offset::from(tok_end),
            },
            significance,
        });
        cursor = cursor.max(tok_end);
    }
    while let Some(&(child_start, child_end)) = child_spans.get(child_idx) {
        if child_start >= end {
            break;
        }
        push_whitespace_gap(cursor, child_start, out);
        cursor = cursor.max(child_end.min(end));
        child_idx += 1;
    }
    push_whitespace_gap(cursor, end, out);
}

/// Collect raw `#` comments from Ruff's pre-lexed token stream lazily on demand.
pub(super) fn collect_comments(tokens: &[RuffToken], source: &str) -> Box<[RawComment]> {
    let mut out = Vec::new();
    for tok in tokens {
        if tok.kind() != TokenKind::Comment {
            continue;
        }
        let start = tok.start().to_u32();
        let end = tok.end().to_u32();
        let body_end = source
            .get(
                usize::try_from(start).unwrap_or(usize::MAX)
                    ..usize::try_from(end).unwrap_or(usize::MAX),
            )
            .map_or(end, |text| {
                end.saturating_sub(u32::from(text.ends_with('\r')))
            });
        out.push(RawComment {
            span: ByteSpan {
                start: Offset::from(start),
                end: Offset::from(end),
            },
            body: ByteSpan {
                start: Offset::from(start.saturating_add(1)),
                end: Offset::from(body_end),
            },
        });
    }
    out.into_boxed_slice()
}

/// Lexical binding tracked while computing Python `SyntaxProperty::QualifiedName`.
#[derive(Clone)]
enum PyBinding {
    /// Imported module or symbol resolved to its canonical dotted path.
    Import(Box<str>),
    /// Local variable, parameter, target, function, or class shadowing outer imports/builtins.
    Local,
    /// `global name` declaration routing lookup directly to module/builtin scope.
    Global,
    /// `global name` followed by `del name` inside a function (does not mutate module scope).
    GlobalDeleted,
    /// `nonlocal name` declaration routing lookup past this frame to enclosing function scopes.
    Nonlocal,
}

/// Kind of Python lexical scope frame for `CPython` LEGB lookup rules.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PyScopeKind {
    /// Top-level module scope.
    Module,
    /// Function or lambda scope (visible to nested functions).
    Function,
    /// Comprehension scope (skipped as a walrus `:=` target per PEP 572).
    Comprehension,
    /// Class body scope (visible directly in the class body, skipped by nested scopes per LEGB).
    Class,
}

/// One lexical scope frame in Python's LEGB chain.
struct PyScope {
    /// Scope kind controlling nested-lookup visibility.
    kind: PyScopeKind,
    /// Active bindings in this scope frame.
    bindings: std::collections::HashMap<Box<str>, PyBinding>,
}

/// Lexical scope walker collecting Python `SyntaxProperty::QualifiedName` per expression span.
struct ScopeWalker {
    /// Lexical scope stack from module root (index 0) to innermost block/comprehension.
    scopes: Vec<PyScope>,
    /// Whole-module top-level bindings for late resolution inside function/class bodies.
    module_late: std::collections::HashMap<Box<str>, PyBinding>,
    /// Resolved qualified names keyed by `(start, end)` byte span.
    out: std::collections::HashMap<(u32, u32), Box<str>>,
}

impl<'a> ruff_python_ast::visitor::Visitor<'a> for ScopeWalker {
    fn visit_stmt(&mut self, stmt: &'a ruff_python_ast::Stmt) {
        visit_py_stmt(self, stmt);
    }
    fn visit_expr(&mut self, expr: &'a ruff_python_ast::Expr) {
        visit_py_expr(self, expr);
    }
}

/// Collect top-level module bindings across the whole module for late lookup inside nested scopes.
fn collect_module_late_bindings(
    stmts: &[ruff_python_ast::Stmt],
    out: &mut std::collections::HashMap<Box<str>, PyBinding>,
) {
    let mut scratch = vec![PyScope {
        kind: PyScopeKind::Module,
        bindings: std::collections::HashMap::new(),
    }];
    collect_module_late_stmts(stmts, &mut scratch);
    if let Some(module_scope) = scratch.pop() {
        *out = module_scope.bindings;
    }
}

/// Walk module-level statements (without entering `def`/`class` bodies) to record late bindings.
fn collect_module_late_stmts(stmts: &[ruff_python_ast::Stmt], scopes: &mut [PyScope]) {
    for stmt in stmts {
        match stmt {
            ruff_python_ast::Stmt::Import(_) | ruff_python_ast::Stmt::ImportFrom(_) => {
                record_import(stmt, scopes);
            }
            ruff_python_ast::Stmt::FunctionDef(node) => {
                bind_py_scope(scopes, node.name.as_str(), PyBinding::Local);
            }
            ruff_python_ast::Stmt::ClassDef(node) => {
                bind_py_scope(scopes, node.name.as_str(), PyBinding::Local);
            }
            ruff_python_ast::Stmt::Assign(node) => {
                for target in &node.targets {
                    bind_py_target(target, scopes);
                }
            }
            ruff_python_ast::Stmt::AnnAssign(node) => bind_py_target(&node.target, scopes),
            ruff_python_ast::Stmt::AugAssign(node) => bind_py_target(&node.target, scopes),
            ruff_python_ast::Stmt::TypeAlias(node) => bind_py_target(&node.name, scopes),
            ruff_python_ast::Stmt::For(node) => {
                bind_py_target(&node.target, scopes);
                collect_module_late_stmts(&node.body, scopes);
                collect_module_late_stmts(&node.orelse, scopes);
            }
            ruff_python_ast::Stmt::While(node) => {
                collect_module_late_stmts(&node.body, scopes);
                collect_module_late_stmts(&node.orelse, scopes);
            }
            ruff_python_ast::Stmt::If(node) => {
                collect_module_late_stmts(&node.body, scopes);
                for clause in &node.elif_else_clauses {
                    collect_module_late_stmts(&clause.body, scopes);
                }
            }
            ruff_python_ast::Stmt::With(node) => {
                for item in &node.items {
                    if let Some(vars) = &item.optional_vars {
                        bind_py_target(vars, scopes);
                    }
                }
                collect_module_late_stmts(&node.body, scopes);
            }
            ruff_python_ast::Stmt::Try(node) => {
                collect_module_late_stmts(&node.body, scopes);
                for ruff_python_ast::ExceptHandler::ExceptHandler(handler) in &node.handlers {
                    if let Some(name) = &handler.name {
                        bind_py_scope(scopes, name.as_str(), PyBinding::Local);
                    }
                    collect_module_late_stmts(&handler.body, scopes);
                }
                collect_module_late_stmts(&node.orelse, scopes);
                collect_module_late_stmts(&node.finalbody, scopes);
            }
            ruff_python_ast::Stmt::Match(node) => {
                for case in &node.cases {
                    if let Some(top) = scopes.last_mut() {
                        hoist_pattern_into(&case.pattern, top);
                    }
                    collect_module_late_stmts(&case.body, scopes);
                }
            }
            ruff_python_ast::Stmt::Return(_)
            | ruff_python_ast::Stmt::Delete(_)
            | ruff_python_ast::Stmt::Raise(_)
            | ruff_python_ast::Stmt::Assert(_)
            | ruff_python_ast::Stmt::Global(_)
            | ruff_python_ast::Stmt::Nonlocal(_)
            | ruff_python_ast::Stmt::Expr(_)
            | ruff_python_ast::Stmt::Pass(_)
            | ruff_python_ast::Stmt::Break(_)
            | ruff_python_ast::Stmt::Continue(_)
            | ruff_python_ast::Stmt::IpyEscapeCommand(_) => {}
        }
    }
}

/// Resolve scope-aware Python `SyntaxProperty::QualifiedName` for every `Name` and `Attribute`.
pub(super) fn collect_qualified_names(
    module: &ruff_python_ast::Mod,
) -> std::collections::HashMap<(u32, u32), Box<str>> {
    let mut module_late = std::collections::HashMap::new();
    if let ruff_python_ast::Mod::Module(body) = module {
        collect_module_late_bindings(&body.body, &mut module_late);
    }
    let mut walker = ScopeWalker {
        scopes: vec![PyScope {
            kind: PyScopeKind::Module,
            bindings: std::collections::HashMap::new(),
        }],
        module_late,
        out: std::collections::HashMap::new(),
    };
    match module {
        ruff_python_ast::Mod::Module(body) => {
            ruff_python_ast::visitor::walk_body(&mut walker, &body.body);
        }
        ruff_python_ast::Mod::Expression(expr) => {
            ruff_python_ast::visitor::Visitor::visit_expr(&mut walker, &expr.body);
        }
    }
    walker.out
}

/// Record module/symbol imports from `import` or `from ... import` into the active lexical scope.
fn record_import(stmt: &ruff_python_ast::Stmt, scopes: &mut [PyScope]) {
    if let ruff_python_ast::Stmt::Import(imp) = stmt {
        for alias in &imp.names {
            let target = alias.name.as_str();
            let local = alias.asname.as_ref().map_or_else(
                || target.split('.').next().unwrap_or(target),
                ruff_python_ast::Identifier::as_str,
            );
            let resolved = if alias.asname.is_some() {
                target
            } else {
                local
            };
            bind_py_scope(scopes, local, PyBinding::Import(resolved.into()));
        }
    } else if let ruff_python_ast::Stmt::ImportFrom(imp) = stmt {
        if imp.level > 0 {
            for alias in &imp.names {
                let name = alias.name.as_str();
                if name != "*" {
                    let local = alias
                        .asname
                        .as_ref()
                        .map_or(name, ruff_python_ast::Identifier::as_str);
                    bind_py_scope(scopes, local, PyBinding::Local);
                }
            }
        } else if let Some(module) = imp.module.as_ref() {
            for alias in &imp.names {
                let name = alias.name.as_str();
                if name != "*" {
                    let local = alias
                        .asname
                        .as_ref()
                        .map_or(name, ruff_python_ast::Identifier::as_str);
                    let full = format!("{}.{name}", module.as_str());
                    bind_py_scope(scopes, local, PyBinding::Import(full.into_boxed_str()));
                }
            }
        } else {
            // `from . import ...` handled above; empty absolute module cannot occur in valid Python.
        }
    } else {
        // Non-import statement.
    }
}

/// Visit parameter default expressions in the enclosing scope before entering a function/lambda body.
fn visit_py_param_defaults(walker: &mut ScopeWalker, params: &ruff_python_ast::Parameters) {
    for param in params
        .posonlyargs
        .iter()
        .chain(&params.args)
        .chain(&params.kwonlyargs)
    {
        if let Some(default) = &param.default {
            ruff_python_ast::visitor::Visitor::visit_expr(walker, default);
        }
        if let Some(annotation) = &param.parameter.annotation {
            ruff_python_ast::visitor::Visitor::visit_expr(walker, annotation);
        }
    }
    if let Some(vararg) = &params.vararg
        && let Some(annotation) = &vararg.annotation
    {
        ruff_python_ast::visitor::Visitor::visit_expr(walker, annotation);
    }
    if let Some(kwarg) = &params.kwarg
        && let Some(annotation) = &kwarg.annotation
    {
        ruff_python_ast::visitor::Visitor::visit_expr(walker, annotation);
    }
}

/// Record `global` / `nonlocal` declarations directly into `scope` without crossing nested scopes.
fn collect_scope_directives(stmts: &[ruff_python_ast::Stmt], scope: &mut PyScope) {
    for stmt in stmts {
        match stmt {
            ruff_python_ast::Stmt::Global(node) => {
                for name in &node.names {
                    let _prev = scope
                        .bindings
                        .insert(name.as_str().into(), PyBinding::Global);
                }
            }
            ruff_python_ast::Stmt::Nonlocal(node) => {
                for name in &node.names {
                    let _prev = scope
                        .bindings
                        .insert(name.as_str().into(), PyBinding::Nonlocal);
                }
            }
            ruff_python_ast::Stmt::If(node) => {
                collect_scope_directives(&node.body, scope);
                for clause in &node.elif_else_clauses {
                    collect_scope_directives(&clause.body, scope);
                }
            }
            ruff_python_ast::Stmt::For(node) => {
                collect_scope_directives(&node.body, scope);
                collect_scope_directives(&node.orelse, scope);
            }
            ruff_python_ast::Stmt::While(node) => {
                collect_scope_directives(&node.body, scope);
                collect_scope_directives(&node.orelse, scope);
            }
            ruff_python_ast::Stmt::With(node) => {
                collect_scope_directives(&node.body, scope);
            }
            ruff_python_ast::Stmt::Try(node) => {
                collect_scope_directives(&node.body, scope);
                for ruff_python_ast::ExceptHandler::ExceptHandler(handler) in &node.handlers {
                    collect_scope_directives(&handler.body, scope);
                }
                collect_scope_directives(&node.orelse, scope);
                collect_scope_directives(&node.finalbody, scope);
            }
            ruff_python_ast::Stmt::Match(node) => {
                for case in &node.cases {
                    collect_scope_directives(&case.body, scope);
                }
            }
            ruff_python_ast::Stmt::FunctionDef(_)
            | ruff_python_ast::Stmt::ClassDef(_)
            | ruff_python_ast::Stmt::Return(_)
            | ruff_python_ast::Stmt::Delete(_)
            | ruff_python_ast::Stmt::TypeAlias(_)
            | ruff_python_ast::Stmt::Assign(_)
            | ruff_python_ast::Stmt::AugAssign(_)
            | ruff_python_ast::Stmt::AnnAssign(_)
            | ruff_python_ast::Stmt::Raise(_)
            | ruff_python_ast::Stmt::Assert(_)
            | ruff_python_ast::Stmt::Import(_)
            | ruff_python_ast::Stmt::ImportFrom(_)
            | ruff_python_ast::Stmt::Expr(_)
            | ruff_python_ast::Stmt::Pass(_)
            | ruff_python_ast::Stmt::Break(_)
            | ruff_python_ast::Stmt::Continue(_)
            | ruff_python_ast::Stmt::IpyEscapeCommand(_) => {}
        }
    }
}

/// Bind target names into `scope` unless already marked `global` or `nonlocal`.
fn hoist_target_into(target: &ruff_python_ast::Expr, scope: &mut PyScope) {
    if let ruff_python_ast::Expr::Name(name) = target {
        let _entry = scope
            .bindings
            .entry(name.id.as_str().into())
            .or_insert(PyBinding::Local);
    } else if let ruff_python_ast::Expr::Tuple(tuple) = target {
        for elt in &tuple.elts {
            hoist_target_into(elt, scope);
        }
    } else if let ruff_python_ast::Expr::List(list) = target {
        for elt in &list.elts {
            hoist_target_into(elt, scope);
        }
    } else if let ruff_python_ast::Expr::Starred(starred) = target {
        hoist_target_into(&starred.value, scope);
    } else {
        // Attribute/subscript targets do not bind a local variable.
    }
}

/// Bind pattern names from `match ... case` into `scope` unless already marked `global` or `nonlocal`.
fn hoist_pattern_into(pat: &ruff_python_ast::Pattern, scope: &mut PyScope) {
    match pat {
        ruff_python_ast::Pattern::MatchAs(node) => {
            if let Some(name) = &node.name {
                let _entry = scope
                    .bindings
                    .entry(name.as_str().into())
                    .or_insert(PyBinding::Local);
            }
            if let Some(inner) = &node.pattern {
                hoist_pattern_into(inner, scope);
            }
        }
        ruff_python_ast::Pattern::MatchStar(node) => {
            if let Some(name) = &node.name {
                let _entry = scope
                    .bindings
                    .entry(name.as_str().into())
                    .or_insert(PyBinding::Local);
            }
        }
        ruff_python_ast::Pattern::MatchSequence(node) => {
            for item in &node.patterns {
                hoist_pattern_into(item, scope);
            }
        }
        ruff_python_ast::Pattern::MatchMapping(node) => {
            for item in &node.patterns {
                hoist_pattern_into(item, scope);
            }
            if let Some(rest) = &node.rest {
                let _entry = scope
                    .bindings
                    .entry(rest.as_str().into())
                    .or_insert(PyBinding::Local);
            }
        }
        ruff_python_ast::Pattern::MatchClass(node) => {
            for item in &node.arguments.patterns {
                hoist_pattern_into(item, scope);
            }
            for kw in &node.arguments.keywords {
                hoist_pattern_into(&kw.pattern, scope);
            }
        }
        ruff_python_ast::Pattern::MatchOr(node) => {
            for item in &node.patterns {
                hoist_pattern_into(item, scope);
            }
        }
        ruff_python_ast::Pattern::MatchValue(_) | ruff_python_ast::Pattern::MatchSingleton(_) => {}
    }
}

/// Hoist names introduced by a Python `import` / `from ... import` inside a function body.
fn hoist_py_import(stmt: &ruff_python_ast::Stmt, scope: &mut PyScope) {
    if let ruff_python_ast::Stmt::Import(imp) = stmt {
        for alias in &imp.names {
            let target = alias.name.as_str();
            let local = alias.asname.as_ref().map_or_else(
                || target.split('.').next().unwrap_or(target),
                ruff_python_ast::Identifier::as_str,
            );
            let _entry = scope
                .bindings
                .entry(local.into())
                .or_insert(PyBinding::Local);
        }
    } else if let ruff_python_ast::Stmt::ImportFrom(imp) = stmt {
        for alias in &imp.names {
            let name = alias.name.as_str();
            if name != "*" {
                let local = alias
                    .asname
                    .as_ref()
                    .map_or(name, ruff_python_ast::Identifier::as_str);
                let _entry = scope
                    .bindings
                    .entry(local.into())
                    .or_insert(PyBinding::Local);
            }
        }
    } else {
        // Non-import statement.
    }
}

/// Hoist walrus (`:=`) targets inside function-body expressions (including enclosing-scope defaults).
struct NamedTargetHoister<'a>(&'a mut PyScope);

impl<'a> ruff_python_ast::visitor::Visitor<'a> for NamedTargetHoister<'_> {
    fn visit_stmt(&mut self, stmt: &'a ruff_python_ast::Stmt) {
        if let ruff_python_ast::Stmt::FunctionDef(def) = stmt {
            for dec in &def.decorator_list {
                ruff_python_ast::visitor::Visitor::visit_expr(self, &dec.expression);
            }
            for param in def
                .parameters
                .posonlyargs
                .iter()
                .chain(&def.parameters.args)
                .chain(&def.parameters.kwonlyargs)
            {
                if let Some(default) = &param.default {
                    ruff_python_ast::visitor::Visitor::visit_expr(self, default);
                }
                if let Some(annotation) = &param.parameter.annotation {
                    ruff_python_ast::visitor::Visitor::visit_expr(self, annotation);
                }
            }
            if let Some(vararg) = &def.parameters.vararg
                && let Some(annotation) = &vararg.annotation
            {
                ruff_python_ast::visitor::Visitor::visit_expr(self, annotation);
            }
            if let Some(kwarg) = &def.parameters.kwarg
                && let Some(annotation) = &kwarg.annotation
            {
                ruff_python_ast::visitor::Visitor::visit_expr(self, annotation);
            }
            if let Some(returns) = &def.returns {
                ruff_python_ast::visitor::Visitor::visit_expr(self, returns);
            }
            return;
        }
        if let ruff_python_ast::Stmt::ClassDef(cls) = stmt {
            for dec in &cls.decorator_list {
                ruff_python_ast::visitor::Visitor::visit_expr(self, &dec.expression);
            }
            if let Some(args) = &cls.arguments {
                ruff_python_ast::visitor::walk_arguments(self, args);
            }
            return;
        }
        ruff_python_ast::visitor::walk_stmt(self, stmt);
    }

    fn visit_expr(&mut self, expr: &'a ruff_python_ast::Expr) {
        if let ruff_python_ast::Expr::Lambda(lam) = expr {
            if let Some(params) = &lam.parameters {
                for param in params
                    .posonlyargs
                    .iter()
                    .chain(&params.args)
                    .chain(&params.kwonlyargs)
                {
                    if let Some(default) = &param.default {
                        ruff_python_ast::visitor::Visitor::visit_expr(self, default);
                    }
                }
            }
            return;
        }
        if let ruff_python_ast::Expr::Named(named) = expr {
            hoist_target_into(&named.target, self.0);
        }
        ruff_python_ast::visitor::walk_expr(self, expr);
    }
}

/// Pre-hoist all Python function-local bindings before walking the function body (`CPython` scoping).
fn hoist_py_function_locals(stmts: &[ruff_python_ast::Stmt], scope: &mut PyScope) {
    for stmt in stmts {
        match stmt {
            ruff_python_ast::Stmt::Assign(node) => {
                for target in &node.targets {
                    hoist_target_into(target, scope);
                }
            }
            ruff_python_ast::Stmt::AnnAssign(node) => hoist_target_into(&node.target, scope),
            ruff_python_ast::Stmt::AugAssign(node) => hoist_target_into(&node.target, scope),
            ruff_python_ast::Stmt::Delete(node) => {
                for target in &node.targets {
                    hoist_target_into(target, scope);
                }
            }
            ruff_python_ast::Stmt::TypeAlias(node) => hoist_target_into(&node.name, scope),
            ruff_python_ast::Stmt::FunctionDef(node) => {
                let _entry = scope
                    .bindings
                    .entry(node.name.as_str().into())
                    .or_insert(PyBinding::Local);
            }
            ruff_python_ast::Stmt::ClassDef(node) => {
                let _entry = scope
                    .bindings
                    .entry(node.name.as_str().into())
                    .or_insert(PyBinding::Local);
            }
            ruff_python_ast::Stmt::Import(_) | ruff_python_ast::Stmt::ImportFrom(_) => {
                hoist_py_import(stmt, scope);
            }
            ruff_python_ast::Stmt::For(node) => {
                hoist_target_into(&node.target, scope);
                hoist_py_function_locals(&node.body, scope);
                hoist_py_function_locals(&node.orelse, scope);
            }
            ruff_python_ast::Stmt::While(node) => {
                hoist_py_function_locals(&node.body, scope);
                hoist_py_function_locals(&node.orelse, scope);
            }
            ruff_python_ast::Stmt::If(node) => {
                hoist_py_function_locals(&node.body, scope);
                for clause in &node.elif_else_clauses {
                    hoist_py_function_locals(&clause.body, scope);
                }
            }
            ruff_python_ast::Stmt::With(node) => {
                for item in &node.items {
                    if let Some(vars) = &item.optional_vars {
                        hoist_target_into(vars, scope);
                    }
                }
                hoist_py_function_locals(&node.body, scope);
            }
            ruff_python_ast::Stmt::Try(node) => {
                hoist_py_function_locals(&node.body, scope);
                for ruff_python_ast::ExceptHandler::ExceptHandler(handler) in &node.handlers {
                    if let Some(name) = &handler.name {
                        let _entry = scope
                            .bindings
                            .entry(name.as_str().into())
                            .or_insert(PyBinding::Local);
                    }
                    hoist_py_function_locals(&handler.body, scope);
                }
                hoist_py_function_locals(&node.orelse, scope);
                hoist_py_function_locals(&node.finalbody, scope);
            }
            ruff_python_ast::Stmt::Match(node) => {
                for case in &node.cases {
                    hoist_pattern_into(&case.pattern, scope);
                    hoist_py_function_locals(&case.body, scope);
                }
            }
            ruff_python_ast::Stmt::Return(_)
            | ruff_python_ast::Stmt::Raise(_)
            | ruff_python_ast::Stmt::Assert(_)
            | ruff_python_ast::Stmt::Global(_)
            | ruff_python_ast::Stmt::Nonlocal(_)
            | ruff_python_ast::Stmt::Expr(_)
            | ruff_python_ast::Stmt::Pass(_)
            | ruff_python_ast::Stmt::Break(_)
            | ruff_python_ast::Stmt::Continue(_)
            | ruff_python_ast::Stmt::IpyEscapeCommand(_) => {}
        }
    }
}

/// Visit read subexpressions embedded inside a Python assignment/delete target (e.g. `arr[eval()] = 1`).
fn visit_py_target_subexprs(walker: &mut ScopeWalker, target: &ruff_python_ast::Expr) {
    if let ruff_python_ast::Expr::Name(_) = target {
        return;
    }
    if let ruff_python_ast::Expr::Attribute(attr) = target {
        ruff_python_ast::visitor::Visitor::visit_expr(walker, &attr.value);
    } else if let ruff_python_ast::Expr::Subscript(sub) = target {
        ruff_python_ast::visitor::Visitor::visit_expr(walker, &sub.value);
        ruff_python_ast::visitor::Visitor::visit_expr(walker, &sub.slice);
    } else if let ruff_python_ast::Expr::Tuple(tuple) = target {
        for elt in &tuple.elts {
            visit_py_target_subexprs(walker, elt);
        }
    } else if let ruff_python_ast::Expr::List(list) = target {
        for elt in &list.elts {
            visit_py_target_subexprs(walker, elt);
        }
    } else if let ruff_python_ast::Expr::Starred(starred) = target {
        visit_py_target_subexprs(walker, &starred.value);
    } else {
        ruff_python_ast::visitor::Visitor::visit_expr(walker, target);
    }
}

/// Bind PEP 695 type parameters (`def f[T]`, `class C[T]`, `type A[T] = ...`) as locals in the active scope.
fn bind_py_type_params(
    type_params: Option<&ruff_python_ast::TypeParams>,
    scopes: &mut [PyScope],
) {
    let Some(params) = type_params else {
        return;
    };
    for param in &params.type_params {
        let name = match param {
            ruff_python_ast::TypeParam::TypeVar(node) => node.name.as_str(),
            ruff_python_ast::TypeParam::TypeVarTuple(node) => node.name.as_str(),
            ruff_python_ast::TypeParam::ParamSpec(node) => node.name.as_str(),
        };
        bind_py_scope(scopes, name, PyBinding::Local);
    }
}

/// Visit a Python `def` / `async def` with enclosing defaults/annotations and hoisted locals.
fn visit_py_func_def(walker: &mut ScopeWalker, def: &ruff_python_ast::StmtFunctionDef) {
    for dec in &def.decorator_list {
        ruff_python_ast::visitor::Visitor::visit_expr(walker, &dec.expression);
    }
    let has_tp = def.type_params.is_some();
    if has_tp {
        walker.scopes.push(PyScope {
            kind: PyScopeKind::Function,
            bindings: std::collections::HashMap::new(),
        });
        bind_py_type_params(def.type_params.as_deref(), &mut walker.scopes);
    }
    visit_py_param_defaults(walker, &def.parameters);
    if let Some(returns) = &def.returns {
        ruff_python_ast::visitor::Visitor::visit_expr(walker, returns);
    }
    if has_tp {
        let _popped = walker.scopes.pop();
    }
    bind_py_scope(&mut walker.scopes, def.name.as_str(), PyBinding::Local);
    if has_tp {
        walker.scopes.push(PyScope {
            kind: PyScopeKind::Function,
            bindings: std::collections::HashMap::new(),
        });
        bind_py_type_params(def.type_params.as_deref(), &mut walker.scopes);
    }
    let mut frame = PyScope {
        kind: PyScopeKind::Function,
        bindings: std::collections::HashMap::new(),
    };
    collect_scope_directives(&def.body, &mut frame);
    hoist_py_function_locals(&def.body, &mut frame);
    let mut walrus = NamedTargetHoister(&mut frame);
    ruff_python_ast::visitor::walk_body(&mut walrus, &def.body);
    walker.scopes.push(frame);
    bind_py_params(&def.parameters, &mut walker.scopes);
    ruff_python_ast::visitor::walk_body(walker, &def.body);
    let _popped = walker.scopes.pop();
    if has_tp {
        let _popped = walker.scopes.pop();
    }
}

/// Visit a Python `class` body inside a `PyScopeKind::Class` frame.
fn visit_py_class_def(walker: &mut ScopeWalker, cls: &ruff_python_ast::StmtClassDef) {
    for dec in &cls.decorator_list {
        ruff_python_ast::visitor::Visitor::visit_expr(walker, &dec.expression);
    }
    let has_tp = cls.type_params.is_some();
    if has_tp {
        walker.scopes.push(PyScope {
            kind: PyScopeKind::Function,
            bindings: std::collections::HashMap::new(),
        });
        bind_py_type_params(cls.type_params.as_deref(), &mut walker.scopes);
    }
    if let Some(args) = &cls.arguments {
        ruff_python_ast::visitor::walk_arguments(walker, args);
    }
    if has_tp {
        let _popped = walker.scopes.pop();
    }
    bind_py_scope(&mut walker.scopes, cls.name.as_str(), PyBinding::Local);
    if has_tp {
        walker.scopes.push(PyScope {
            kind: PyScopeKind::Function,
            bindings: std::collections::HashMap::new(),
        });
        bind_py_type_params(cls.type_params.as_deref(), &mut walker.scopes);
    }
    let mut frame = PyScope {
        kind: PyScopeKind::Class,
        bindings: std::collections::HashMap::new(),
    };
    collect_scope_directives(&cls.body, &mut frame);
    walker.scopes.push(frame);
    ruff_python_ast::visitor::walk_body(walker, &cls.body);
    let _popped = walker.scopes.pop();
    if has_tp {
        let _popped = walker.scopes.pop();
    }
}

/// Visit a Python `try / except / else / finally` statement maintaining handler bindings.
fn visit_py_try(walker: &mut ScopeWalker, node: &ruff_python_ast::StmtTry) {
    ruff_python_ast::visitor::walk_body(walker, &node.body);
    for handler in &node.handlers {
        let ruff_python_ast::ExceptHandler::ExceptHandler(inner) = handler;
        if let Some(ty) = &inner.type_ {
            ruff_python_ast::visitor::Visitor::visit_expr(walker, ty);
        }
        if let Some(name) = &inner.name {
            bind_py_scope(&mut walker.scopes, name.as_str(), PyBinding::Local);
        }
        ruff_python_ast::visitor::walk_body(walker, &inner.body);
    }
    ruff_python_ast::visitor::walk_body(walker, &node.orelse);
    ruff_python_ast::visitor::walk_body(walker, &node.finalbody);
}

/// Visit one Python statement maintaining scope frames and shadowing bindings.
fn visit_py_stmt(walker: &mut ScopeWalker, stmt: &ruff_python_ast::Stmt) {
    match stmt {
        ruff_python_ast::Stmt::Import(_) | ruff_python_ast::Stmt::ImportFrom(_) => {
            record_import(stmt, &mut walker.scopes);
        }
        ruff_python_ast::Stmt::FunctionDef(def) => visit_py_func_def(walker, def),
        ruff_python_ast::Stmt::ClassDef(cls) => visit_py_class_def(walker, cls),
        ruff_python_ast::Stmt::Assign(node) => {
            ruff_python_ast::visitor::Visitor::visit_expr(walker, &node.value);
            for target in &node.targets {
                visit_py_target_subexprs(walker, target);
                bind_py_target(target, &mut walker.scopes);
            }
        }
        ruff_python_ast::Stmt::AnnAssign(node) => {
            ruff_python_ast::visitor::Visitor::visit_expr(walker, &node.annotation);
            visit_py_target_subexprs(walker, &node.target);
            if let Some(val) = &node.value {
                ruff_python_ast::visitor::Visitor::visit_expr(walker, val);
            }
            bind_py_target(&node.target, &mut walker.scopes);
        }
        ruff_python_ast::Stmt::AugAssign(node) => {
            visit_py_target_subexprs(walker, &node.target);
            ruff_python_ast::visitor::Visitor::visit_expr(walker, &node.value);
            bind_py_target(&node.target, &mut walker.scopes);
        }
        ruff_python_ast::Stmt::Delete(node) => {
            for target in &node.targets {
                visit_py_target_subexprs(walker, target);
                delete_py_target(target, &mut walker.scopes);
            }
        }
        ruff_python_ast::Stmt::For(node) => {
            ruff_python_ast::visitor::Visitor::visit_expr(walker, &node.iter);
            visit_py_target_subexprs(walker, &node.target);
            bind_py_target(&node.target, &mut walker.scopes);
            ruff_python_ast::visitor::walk_body(walker, &node.body);
            ruff_python_ast::visitor::walk_body(walker, &node.orelse);
        }
        ruff_python_ast::Stmt::With(node) => {
            for item in &node.items {
                ruff_python_ast::visitor::Visitor::visit_expr(walker, &item.context_expr);
                if let Some(vars) = &item.optional_vars {
                    visit_py_target_subexprs(walker, vars);
                    bind_py_target(vars, &mut walker.scopes);
                }
            }
            ruff_python_ast::visitor::walk_body(walker, &node.body);
        }
        ruff_python_ast::Stmt::Try(node) => visit_py_try(walker, node),
        ruff_python_ast::Stmt::Match(node) => {
            ruff_python_ast::visitor::Visitor::visit_expr(walker, &node.subject);
            for case in &node.cases {
                visit_py_pattern_exprs(walker, &case.pattern);
                if let Some(top) = walker.scopes.last_mut() {
                    hoist_pattern_into(&case.pattern, top);
                }
                if let Some(guard) = &case.guard {
                    ruff_python_ast::visitor::Visitor::visit_expr(walker, guard);
                }
                ruff_python_ast::visitor::walk_body(walker, &case.body);
            }
        }
        ruff_python_ast::Stmt::TypeAlias(node) => {
            let has_tp = node.type_params.is_some();
            if has_tp {
                walker.scopes.push(PyScope {
                    kind: PyScopeKind::Function,
                    bindings: std::collections::HashMap::new(),
                });
                bind_py_type_params(node.type_params.as_deref(), &mut walker.scopes);
            }
            ruff_python_ast::visitor::Visitor::visit_expr(walker, &node.value);
            if has_tp {
                let _popped = walker.scopes.pop();
            }
            bind_py_target(&node.name, &mut walker.scopes);
        }
        ruff_python_ast::Stmt::Return(_)
        | ruff_python_ast::Stmt::While(_)
        | ruff_python_ast::Stmt::If(_)
        | ruff_python_ast::Stmt::Raise(_)
        | ruff_python_ast::Stmt::Assert(_)
        | ruff_python_ast::Stmt::Global(_)
        | ruff_python_ast::Stmt::Nonlocal(_)
        | ruff_python_ast::Stmt::Expr(_)
        | ruff_python_ast::Stmt::Pass(_)
        | ruff_python_ast::Stmt::Break(_)
        | ruff_python_ast::Stmt::Continue(_)
        | ruff_python_ast::Stmt::IpyEscapeCommand(_) => {
            ruff_python_ast::visitor::walk_stmt(walker, stmt);
        }
    }
}

/// Visit one Python comprehension inside its own lexical scope.
fn visit_py_comp<'a>(
    walker: &mut ScopeWalker,
    generators: &'a [ruff_python_ast::Comprehension],
    outputs: &[&'a ruff_python_ast::Expr],
) {
    walker.scopes.push(PyScope {
        kind: PyScopeKind::Comprehension,
        bindings: std::collections::HashMap::new(),
    });
    for (idx, clause) in generators.iter().enumerate() {
        if idx == 0 {
            let saved = walker.scopes.pop();
            ruff_python_ast::visitor::Visitor::visit_expr(walker, &clause.iter);
            if let Some(scope) = saved {
                walker.scopes.push(scope);
            }
        } else {
            ruff_python_ast::visitor::Visitor::visit_expr(walker, &clause.iter);
        }
        visit_py_target_subexprs(walker, &clause.target);
        bind_py_target(&clause.target, &mut walker.scopes);
        for cond in &clause.ifs {
            ruff_python_ast::visitor::Visitor::visit_expr(walker, cond);
        }
    }
    for output in outputs {
        ruff_python_ast::visitor::Visitor::visit_expr(walker, output);
    }
    let _popped = walker.scopes.pop();
}

/// Visit expression positions inside a `match ... case` pattern (value, mapping keys, class ref).
fn visit_py_pattern_exprs(walker: &mut ScopeWalker, pat: &ruff_python_ast::Pattern) {
    match pat {
        ruff_python_ast::Pattern::MatchValue(node) => {
            ruff_python_ast::visitor::Visitor::visit_expr(walker, &node.value);
        }
        ruff_python_ast::Pattern::MatchSingleton(_) | ruff_python_ast::Pattern::MatchStar(_) => {}
        ruff_python_ast::Pattern::MatchSequence(node) => {
            for item in &node.patterns {
                visit_py_pattern_exprs(walker, item);
            }
        }
        ruff_python_ast::Pattern::MatchMapping(node) => {
            for key in &node.keys {
                ruff_python_ast::visitor::Visitor::visit_expr(walker, key);
            }
            for item in &node.patterns {
                visit_py_pattern_exprs(walker, item);
            }
        }
        ruff_python_ast::Pattern::MatchClass(node) => {
            ruff_python_ast::visitor::Visitor::visit_expr(walker, &node.cls);
            for item in &node.arguments.patterns {
                visit_py_pattern_exprs(walker, item);
            }
            for kw in &node.arguments.keywords {
                visit_py_pattern_exprs(walker, &kw.pattern);
            }
        }
        ruff_python_ast::Pattern::MatchAs(node) => {
            if let Some(inner) = &node.pattern {
                visit_py_pattern_exprs(walker, inner);
            }
        }
        ruff_python_ast::Pattern::MatchOr(node) => {
            for item in &node.patterns {
                visit_py_pattern_exprs(walker, item);
            }
        }
    }
}

/// Visit one Python expression recording scope-resolved qualified names.
fn visit_py_expr(walker: &mut ScopeWalker, expr: &ruff_python_ast::Expr) {
    match expr {
        ruff_python_ast::Expr::Name(name) => {
            if let Some(resolved) =
                resolve_py_root(name.id.as_str(), &walker.scopes, &walker.module_late)
            {
                let _prev = walker.out.insert(
                    (name.start().to_u32(), name.end().to_u32()),
                    resolved.into_owned().into_boxed_str(),
                );
            }
        }
        ruff_python_ast::Expr::Attribute(attr) => {
            record_py_attr(attr, &walker.scopes, &walker.module_late, &mut walker.out);
            ruff_python_ast::visitor::Visitor::visit_expr(walker, &attr.value);
        }
        ruff_python_ast::Expr::Lambda(lam) => {
            if let Some(params) = &lam.parameters {
                visit_py_param_defaults(walker, params);
            }
            let mut scope = PyScope {
                kind: PyScopeKind::Function,
                bindings: std::collections::HashMap::new(),
            };
            ruff_python_ast::visitor::Visitor::visit_expr(&mut NamedTargetHoister(&mut scope), &lam.body);
            walker.scopes.push(scope);
            if let Some(params) = &lam.parameters {
                bind_py_params(params, &mut walker.scopes);
            }
            ruff_python_ast::visitor::Visitor::visit_expr(walker, &lam.body);
            let _popped = walker.scopes.pop();
        }
        ruff_python_ast::Expr::ListComp(comp) => {
            visit_py_comp(walker, &comp.generators, &[&comp.elt]);
        }
        ruff_python_ast::Expr::SetComp(comp) => {
            visit_py_comp(walker, &comp.generators, &[&comp.elt]);
        }
        ruff_python_ast::Expr::Generator(comp) => {
            visit_py_comp(walker, &comp.generators, &[&comp.elt]);
        }
        ruff_python_ast::Expr::DictComp(comp) => {
            if let Some(key) = &comp.key {
                visit_py_comp(walker, &comp.generators, &[key, &comp.value]);
            } else {
                visit_py_comp(walker, &comp.generators, &[&comp.value]);
            }
        }
        ruff_python_ast::Expr::Named(named) => {
            ruff_python_ast::visitor::Visitor::visit_expr(walker, &named.value);
            bind_py_named_target(&named.target, &mut walker.scopes);
        }
        ruff_python_ast::Expr::BoolOp(_)
        | ruff_python_ast::Expr::BinOp(_)
        | ruff_python_ast::Expr::UnaryOp(_)
        | ruff_python_ast::Expr::If(_)
        | ruff_python_ast::Expr::Dict(_)
        | ruff_python_ast::Expr::Set(_)
        | ruff_python_ast::Expr::Await(_)
        | ruff_python_ast::Expr::Yield(_)
        | ruff_python_ast::Expr::YieldFrom(_)
        | ruff_python_ast::Expr::Compare(_)
        | ruff_python_ast::Expr::Call(_)
        | ruff_python_ast::Expr::FString(_)
        | ruff_python_ast::Expr::TString(_)
        | ruff_python_ast::Expr::StringLiteral(_)
        | ruff_python_ast::Expr::BytesLiteral(_)
        | ruff_python_ast::Expr::NumberLiteral(_)
        | ruff_python_ast::Expr::BooleanLiteral(_)
        | ruff_python_ast::Expr::NoneLiteral(_)
        | ruff_python_ast::Expr::EllipsisLiteral(_)
        | ruff_python_ast::Expr::Subscript(_)
        | ruff_python_ast::Expr::Starred(_)
        | ruff_python_ast::Expr::List(_)
        | ruff_python_ast::Expr::Tuple(_)
        | ruff_python_ast::Expr::Slice(_)
        | ruff_python_ast::Expr::IpyEscapeCommand(_) => {
            ruff_python_ast::visitor::walk_expr(walker, expr);
        }
    }
}

/// Bind `name` into the innermost lexical scope without mutating enclosing module/function frames.
fn bind_py_scope(scopes: &mut [PyScope], name: &str, binding: PyBinding) {
    if let Some(top) = scopes.last_mut() {
        let key: Box<str> = nfkc_ident(name).into_owned().into_boxed_str();
        let _prev = top.bindings.insert(key, binding);
    }
}

/// Bind a PEP 572 walrus (`:=`) target into the nearest enclosing non-comprehension scope.
fn bind_py_named_target(target: &ruff_python_ast::Expr, scopes: &mut [PyScope]) {
    if let ruff_python_ast::Expr::Name(name) = target
        && let Some(owner) = scopes
            .iter_mut()
            .rev()
            .find(|scope| scope.kind != PyScopeKind::Comprehension)
    {
        let key: Box<str> = nfkc_ident(name.id.as_str()).into_owned().into_boxed_str();
        let _prev = owner.bindings.insert(key, PyBinding::Local);
    }
}

/// Apply `del target` in the active Python scope while honoring `global` / `nonlocal` declarations.
fn delete_py_target(target: &ruff_python_ast::Expr, scopes: &mut [PyScope]) {
    if let ruff_python_ast::Expr::Name(name) = target {
        let Some(top) = scopes.last_mut() else {
            return;
        };
        if top.kind == PyScopeKind::Module {
            let _removed = top.bindings.remove(name.id.as_str());
            return;
        }
        match top.bindings.get(name.id.as_str()) {
            Some(PyBinding::Global | PyBinding::GlobalDeleted) => {
                let _prev = top
                    .bindings
                    .insert(name.id.as_str().into(), PyBinding::GlobalDeleted);
            }
            Some(PyBinding::Nonlocal) => {}
            _ if top.kind == PyScopeKind::Function => {
                let _prev = top
                    .bindings
                    .insert(name.id.as_str().into(), PyBinding::Local);
            }
            _ => {
                let _removed = top.bindings.remove(name.id.as_str());
            }
        }
    } else if let ruff_python_ast::Expr::Tuple(tuple) = target {
        for elt in &tuple.elts {
            delete_py_target(elt, scopes);
        }
    } else if let ruff_python_ast::Expr::List(list) = target {
        for elt in &list.elts {
            delete_py_target(elt, scopes);
        }
    } else {
        // Attribute/subscript deletions do not unbind a lexical name.
    }
}

/// Record all assignment targets inside `target` as local bindings in the active scope.
fn bind_py_target(target: &ruff_python_ast::Expr, scopes: &mut [PyScope]) {
    if let ruff_python_ast::Expr::Name(name) = target {
        bind_py_scope(scopes, name.id.as_str(), PyBinding::Local);
    } else if let ruff_python_ast::Expr::Tuple(tuple) = target {
        for elt in &tuple.elts {
            bind_py_target(elt, scopes);
        }
    } else if let ruff_python_ast::Expr::List(list) = target {
        for elt in &list.elts {
            bind_py_target(elt, scopes);
        }
    } else if let ruff_python_ast::Expr::Starred(starred) = target {
        bind_py_target(&starred.value, scopes);
    } else {
        // Attribute/subscript targets do not bind a new local identifier.
    }
}

/// Bind all parameter names of a Python function or lambda as locals in the active scope.
fn bind_py_params(params: &ruff_python_ast::Parameters, scopes: &mut [PyScope]) {
    for param in params
        .posonlyargs
        .iter()
        .chain(&params.args)
        .chain(&params.kwonlyargs)
    {
        bind_py_scope(scopes, param.parameter.name.as_str(), PyBinding::Local);
    }
    if let Some(vararg) = &params.vararg {
        bind_py_scope(scopes, vararg.name.as_str(), PyBinding::Local);
    }
    if let Some(kwarg) = &params.kwarg {
        bind_py_scope(scopes, kwarg.name.as_str(), PyBinding::Local);
    }
}

/// Resolve `root` through `CPython` LEGB scopes, honoring `global`/`nonlocal`, skipping class frames,
/// and returning `None` (`SyntaxValue::Absent`) for local/shadowed/deleted/unresolved names.
fn resolve_py_root<'a>(
    root: &'a str,
    scopes: &'a [PyScope],
    module_late: &'a std::collections::HashMap<Box<str>, PyBinding>,
) -> Option<Cow<'a, str>> {
    let norm = nfkc_ident(root);
    let key = norm.as_ref();
    let mut skip_to_global = Flag::Lowered;
    let mut global_deleted = Flag::Lowered;
    for (depth, scope) in scopes.iter().rev().enumerate() {
        if skip_to_global == Flag::Raised && scope.kind != PyScopeKind::Module {
            continue;
        }
        if depth > 0 && scope.kind == PyScopeKind::Class {
            continue;
        }
        if let Some(binding) = scope.bindings.get(key) {
            match binding {
                PyBinding::Import(path) => return Some(Cow::Borrowed(path.as_ref())),
                PyBinding::Local => return None,
                PyBinding::Global => skip_to_global = Flag::Raised,
                PyBinding::GlobalDeleted => {
                    global_deleted = Flag::Raised;
                    break;
                }
                PyBinding::Nonlocal => {}
            }
        }
    }
    if global_deleted == Flag::Lowered
        && scopes.len() > 1
        && let Some(binding) = module_late.get(key)
    {
        match binding {
            PyBinding::Import(path) => return Some(Cow::Borrowed(path.as_ref())),
            PyBinding::Local | PyBinding::GlobalDeleted => return None,
            PyBinding::Global | PyBinding::Nonlocal => {}
        }
    }
    if crate::domain::qualification::constants::BUILTINS
        .binary_search_by_key(&key, |item| item.name.0)
        .is_ok()
        || key == "WindowsError"
    {
        Some(Cow::Owned(format!(
            "{}.{key}",
            crate::domain::qualification::constants::BUILTIN_MODULE
        )))
    } else {
        None
    }
}

/// Record the resolved qualified name for a dotted `Attribute` chain if rooted at a `Name`.
fn record_py_attr(
    attr: &ruff_python_ast::ExprAttribute,
    scopes: &[PyScope],
    module_late: &std::collections::HashMap<Box<str>, PyBinding>,
    out: &mut std::collections::HashMap<(u32, u32), Box<str>>,
) {
    let mut parts = vec![nfkc_ident(attr.attr.as_str())];
    let mut cur = attr.value.as_ref();
    let mut root_name = None;
    loop {
        if let ruff_python_ast::Expr::Name(name) = cur {
            root_name = Some(name.id.as_str());
            break;
        }
        if let ruff_python_ast::Expr::Attribute(inner) = cur {
            parts.push(nfkc_ident(inner.attr.as_str()));
            cur = inner.value.as_ref();
            continue;
        }
        break;
    }
    if let Some(root) = root_name
        && let Some(head) = resolve_py_root(root, scopes, module_late)
    {
        parts.reverse();
        let mut full = String::with_capacity(
            head.len() + parts.iter().map(|part| part.len() + 1).sum::<usize>(),
        );
        full.push_str(head.as_ref());
        for part in parts {
            full.push('.');
            full.push_str(part.as_ref());
        }
        let _prev = out.insert(
            (attr.start().to_u32(), attr.end().to_u32()),
            full.into_boxed_str(),
        );
    }
}

/// Resolve a node-local Python language fact directly from `AnyNodeRef`.
pub(super) fn node_fact(
    node: AnyNodeRef<'_>,
    source: &str,
    property: SyntaxProperty,
) -> Result<SyntaxValue, WalkError> {
    match property {
        SyntaxProperty::StaticName => Ok(static_name(node).unwrap_or(SyntaxValue::Absent)),
        SyntaxProperty::StringDecoded
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped => {
            Ok(string_fact(node, source, property).unwrap_or(SyntaxValue::Absent))
        }
        SyntaxProperty::NumericValue
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericDigits => {
            Ok(numeric_fact(node, source, property).unwrap_or(SyntaxValue::Absent))
        }
        SyntaxProperty::ExpressionPure => Ok(expression_pure(node).unwrap_or(SyntaxValue::Absent)),
        SyntaxProperty::ExpressionKey => {
            Ok(expression_key(node, source).unwrap_or(SyntaxValue::Absent))
        }
        SyntaxProperty::QualifiedName
        | SyntaxProperty::NumericSuffix
        | SyntaxProperty::NumericWidth
        | SyntaxProperty::NumericExact
        | SyntaxProperty::NumericOrder
        | SyntaxProperty::NumericIntegerGroup
        | SyntaxProperty::NumericFractionGroup
        | SyntaxProperty::NumericIntegerLength
        | SyntaxProperty::NumericFractionLength
        | SyntaxProperty::RangeStart
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::DecorationTarget
        | SyntaxProperty::DecorationArguments
        | SyntaxProperty::DecorationItem
        | SyntaxProperty::BindingId
        | SyntaxProperty::BindingKind
        | SyntaxProperty::BindingState
        | SyntaxProperty::BindingAccess
        | SyntaxProperty::BindingReads
        | SyntaxProperty::BindingValueReads
        | SyntaxProperty::BindingDepth
        | SyntaxProperty::BindingWrites
        | SyntaxProperty::BindingDeclaration
        | SyntaxProperty::BindingTarget
        | SyntaxProperty::ScopeId
        | SyntaxProperty::FlowReachable
        | SyntaxProperty::FlowImplicitReturn
        | SyntaxProperty::FlowPath
        | SyntaxProperty::PatternStatus
        | SyntaxProperty::PatternFlags
        | SyntaxProperty::PatternCharacter
        | SyntaxProperty::PatternClass
        | SyntaxProperty::PatternReference
        | SyntaxProperty::PatternSequence
        | SyntaxProperty::PatternIssue => Err(WalkError::Unsupported),
    }
}

/// Static identifier name carried directly by a Python AST node (PEP 3131 NFKC normalized).
fn static_name(node: AnyNodeRef<'_>) -> Result<SyntaxValue, FactMiss> {
    let text = if let AnyNodeRef::ExprName(expr) = node {
        expr.id.as_str()
    } else if let AnyNodeRef::Identifier(ident) = node {
        ident.as_str()
    } else if let AnyNodeRef::ExprAttribute(attr) = node {
        attr.attr.as_str()
    } else if let AnyNodeRef::StmtFunctionDef(func) = node {
        func.name.as_str()
    } else if let AnyNodeRef::StmtClassDef(cls) = node {
        cls.name.as_str()
    } else if let AnyNodeRef::Parameter(param) = node {
        param.name.as_str()
    } else if let AnyNodeRef::Alias(alias) = node {
        alias.name.as_str()
    } else if let AnyNodeRef::Keyword(kw) = node {
        kw.arg.as_ref().ok_or(FactMiss::Inapplicable)?.as_str()
    } else {
        return Err(FactMiss::Inapplicable);
    };
    let norm = nfkc_ident(text);
    Ok(SyntaxValue::Text(norm.as_ref().into()))
}

/// Decoded, raw, or escaped string facts for Python string literals.
fn string_fact(
    node: AnyNodeRef<'_>,
    source: &str,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let (decoded, is_raw, raw_slice) = if let AnyNodeRef::ExprStringLiteral(expr) = node {
        let start = usize::from(expr.range().start());
        let end = usize::from(expr.range().end());
        let is_raw = expr.value.iter().all(|part| part.flags.prefix().is_raw());
        (
            expr.value.to_str().to_owned(),
            is_raw,
            source.get(start..end).unwrap_or_default(),
        )
    } else if let AnyNodeRef::StringLiteral(part) = node {
        let start = usize::from(part.range().start());
        let end = usize::from(part.range().end());
        (
            part.value.to_string(),
            part.flags.prefix().is_raw(),
            source.get(start..end).unwrap_or_default(),
        )
    } else {
        return Err(FactMiss::Inapplicable);
    };
    if property == SyntaxProperty::StringDecoded {
        Ok(SyntaxValue::Text(decoded.into()))
    } else if property == SyntaxProperty::StringRaw {
        Ok(SyntaxValue::Number(i64::from(is_raw).into()))
    } else if property == SyntaxProperty::StringEscaped {
        Ok(SyntaxValue::Number(
            i64::from(!is_raw && raw_slice.contains('\\')).into(),
        ))
    } else {
        Err(FactMiss::Inapplicable)
    }
}

/// Numeric literal facts for Python integer and float literals.
fn numeric_fact(
    node: AnyNodeRef<'_>,
    source: &str,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let AnyNodeRef::ExprNumberLiteral(lit) = node else {
        return Err(FactMiss::Inapplicable);
    };
    let start = usize::from(lit.range().start());
    let end = usize::from(lit.range().end());
    let raw = source.get(start..end).unwrap_or_default();
    if property == SyntaxProperty::NumericFloat {
        return Ok(SyntaxValue::Number(
            i64::from(matches!(lit.value, Number::Float(_))).into(),
        ));
    }
    if property == SyntaxProperty::NumericDigits {
        return Ok(SyntaxValue::Text(raw.into()));
    }
    if property == SyntaxProperty::NumericRadix {
        let radix = if raw.starts_with("0x") || raw.starts_with("0X") {
            16_i64
        } else if raw.starts_with("0o") || raw.starts_with("0O") {
            8_i64
        } else if raw.starts_with("0b") || raw.starts_with("0B") {
            2_i64
        } else {
            10_i64
        };
        return Ok(SyntaxValue::Number(radix.into()));
    }
    if property == SyntaxProperty::NumericValue {
        let Number::Int(int) = &lit.value else {
            return Err(FactMiss::Inapplicable);
        };
        let value = int.as_i64().ok_or(FactMiss::Overflow)?;
        return Ok(SyntaxValue::Number(value.into()));
    }
    Err(FactMiss::Inapplicable)
}

/// Whether a single Python expression node itself carries side effects.
const fn is_impure_kind(kind: RuffNode) -> Flag {
    if matches!(
        kind,
        RuffNode::ExprCall
            | RuffNode::ExprAwait
            | RuffNode::ExprYield
            | RuffNode::ExprYieldFrom
            | RuffNode::ExprNamed
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Pure-expression predicate over Python `Expr` nodes.
///
/// Evaluating a `lambda` expression creates a function object without executing its body;
/// only default argument expressions are evaluated at lambda creation time.
fn expression_pure(node: AnyNodeRef<'_>) -> Result<SyntaxValue, FactMiss> {
    struct PurityVisitor {
        impure: Flag,
    }
    impl<'a> SourceOrderVisitor<'a> for PurityVisitor {
        fn enter_node(&mut self, child: AnyNodeRef<'a>) -> TraversalSignal {
            if let AnyNodeRef::ExprLambda(lam) = child {
                if let Some(params) = &lam.parameters {
                    for param in params
                        .posonlyargs
                        .iter()
                        .chain(&params.args)
                        .chain(&params.kwonlyargs)
                    {
                        if let Some(default) = &param.default {
                            self.visit_expr(default);
                            if self.impure == Flag::Raised {
                                break;
                            }
                        }
                    }
                }
                return TraversalSignal::Skip;
            }
            if is_impure_kind(child.kind()) == Flag::Raised {
                self.impure = Flag::Raised;
                TraversalSignal::Skip
            } else {
                TraversalSignal::Traverse
            }
        }
    }
    if !node.is_expression() {
        return Err(FactMiss::Inapplicable);
    }
    if is_impure_kind(node.kind()) == Flag::Raised {
        return Ok(SyntaxValue::Number(0_i64.into()));
    }
    let mut visitor = PurityVisitor {
        impure: Flag::Lowered,
    };
    if let AnyNodeRef::ExprLambda(lam) = node {
        if let Some(params) = &lam.parameters {
            for param in params
                .posonlyargs
                .iter()
                .chain(&params.args)
                .chain(&params.kwonlyargs)
            {
                if let Some(default) = &param.default {
                    visitor.visit_expr(default);
                }
            }
        }
    } else {
        node.visit_source_order(&mut visitor);
    }
    Ok(SyntaxValue::Number(
        i64::from(matches!(visitor.impure, Flag::Lowered)).into(),
    ))
}

/// Canonical structural key over a Python expression, ignoring formatting, parens, and quote style.
fn expression_key(node: AnyNodeRef<'_>, source: &str) -> Result<SyntaxValue, FactMiss> {
    let expr = node.as_expr_ref().ok_or(FactMiss::Inapplicable)?;
    let mut out = String::new();
    write_expr_key(expr, source, &mut out);
    Ok(SyntaxValue::Text(out.into()))
}

/// Append a canonical structural representation of `expr` into `out`.
fn write_expr_key(expr: ruff_python_ast::ExprRef<'_>, source: &str, out: &mut String) {
    use std::fmt::Write as _;
    match expr {
        ruff_python_ast::ExprRef::Name(node) => {
            out.push_str("N(");
            out.push_str(nfkc_ident(node.id.as_str()).as_ref());
            out.push(')');
        }
        ruff_python_ast::ExprRef::NoneLiteral(_) => out.push_str("None"),
        ruff_python_ast::ExprRef::EllipsisLiteral(_) => out.push_str("..."),
        ruff_python_ast::ExprRef::BooleanLiteral(node) => {
            out.push_str(if node.value { "Bool(1)" } else { "Bool(0)" });
        }
        ruff_python_ast::ExprRef::NumberLiteral(node) => match &node.value {
            Number::Int(val) => {
                let _ = write!(out, "Int({val})");
            }
            Number::Float(val) => {
                let _ = write!(out, "Float({:x})", val.to_bits());
            }
            Number::Complex { real, imag } => {
                let _ = write!(out, "Complex({:x},{:x})", real.to_bits(), imag.to_bits());
            }
        },
        ruff_python_ast::ExprRef::StringLiteral(node) => {
            let text = node.value.to_str();
            let _ = write!(out, "Str({}:{})", text.len(), text);
        }
        ruff_python_ast::ExprRef::BytesLiteral(node) => {
            out.push_str("Bytes(");
            for part in &node.value {
                for byte in part.as_slice() {
                    let _ = write!(out, "{byte:02x}");
                }
            }
            out.push(')');
        }
        ruff_python_ast::ExprRef::Attribute(node) => {
            out.push_str("Attr(");
            write_expr_key(ruff_python_ast::ExprRef::from(node.value.as_ref()), source, out);
            out.push('.');
            out.push_str(nfkc_ident(node.attr.as_str()).as_ref());
            out.push(')');
        }
        ruff_python_ast::ExprRef::Subscript(node) => {
            out.push_str("Sub(");
            write_expr_key(ruff_python_ast::ExprRef::from(node.value.as_ref()), source, out);
            out.push('[');
            write_expr_key(ruff_python_ast::ExprRef::from(node.slice.as_ref()), source, out);
            out.push_str("])");
        }
        ruff_python_ast::ExprRef::Slice(node) => {
            out.push_str("Slice(");
            if let Some(lower) = &node.lower {
                write_expr_key(ruff_python_ast::ExprRef::from(lower.as_ref()), source, out);
            }
            out.push(':');
            if let Some(upper) = &node.upper {
                write_expr_key(ruff_python_ast::ExprRef::from(upper.as_ref()), source, out);
            }
            out.push(':');
            if let Some(step) = &node.step {
                write_expr_key(ruff_python_ast::ExprRef::from(step.as_ref()), source, out);
            }
            out.push(')');
        }
        ruff_python_ast::ExprRef::UnaryOp(node) => {
            let _ = write!(out, "Un({:?},", node.op);
            write_expr_key(ruff_python_ast::ExprRef::from(node.operand.as_ref()), source, out);
            out.push(')');
        }
        ruff_python_ast::ExprRef::BinOp(node) => {
            let _ = write!(out, "Bin({:?},", node.op);
            write_expr_key(ruff_python_ast::ExprRef::from(node.left.as_ref()), source, out);
            out.push(',');
            write_expr_key(ruff_python_ast::ExprRef::from(node.right.as_ref()), source, out);
            out.push(')');
        }
        ruff_python_ast::ExprRef::BoolOp(node) => {
            let _ = write!(out, "Bool({:?},", node.op);
            for (idx, val) in node.values.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                write_expr_key(ruff_python_ast::ExprRef::from(val), source, out);
            }
            out.push(')');
        }
        ruff_python_ast::ExprRef::Compare(node) => {
            out.push_str("Cmp(");
            if let Some(first) = node.operands.first() {
                write_expr_key(ruff_python_ast::ExprRef::from(first), source, out);
            }
            for (op, cmp) in node.ops.iter().zip(node.operands.get(1..).unwrap_or_default()) {
                let _ = write!(out, ",{op:?},");
                write_expr_key(ruff_python_ast::ExprRef::from(cmp), source, out);
            }
            out.push(')');
        }
        ruff_python_ast::ExprRef::Call(node) => {
            out.push_str("Call(");
            write_expr_key(ruff_python_ast::ExprRef::from(node.func.as_ref()), source, out);
            out.push('[');
            for (idx, arg) in node.arguments.args.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                write_expr_key(ruff_python_ast::ExprRef::from(arg), source, out);
            }
            out.push(';');
            for (idx, kw) in node.arguments.keywords.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                if let Some(arg) = &kw.arg {
                    out.push_str(nfkc_ident(arg.as_str()).as_ref());
                    out.push('=');
                } else {
                    out.push_str("**");
                }
                write_expr_key(ruff_python_ast::ExprRef::from(&kw.value), source, out);
            }
            out.push_str("])");
        }
        ruff_python_ast::ExprRef::Tuple(node) => {
            out.push_str("Tuple(");
            for (idx, elt) in node.elts.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                write_expr_key(ruff_python_ast::ExprRef::from(elt), source, out);
            }
            out.push(')');
        }
        ruff_python_ast::ExprRef::List(node) => {
            out.push_str("List(");
            for (idx, elt) in node.elts.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                write_expr_key(ruff_python_ast::ExprRef::from(elt), source, out);
            }
            out.push(')');
        }
        ruff_python_ast::ExprRef::Set(node) => {
            out.push_str("Set(");
            for (idx, elt) in node.elts.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                write_expr_key(ruff_python_ast::ExprRef::from(elt), source, out);
            }
            out.push(')');
        }
        ruff_python_ast::ExprRef::Dict(node) => {
            out.push_str("Dict(");
            for (idx, item) in node.items.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                if let Some(key) = &item.key {
                    write_expr_key(ruff_python_ast::ExprRef::from(key), source, out);
                } else {
                    out.push_str("**");
                }
                out.push(':');
                write_expr_key(ruff_python_ast::ExprRef::from(&item.value), source, out);
            }
            out.push(')');
        }
        ruff_python_ast::ExprRef::Starred(node) => {
            out.push_str("Star(");
            write_expr_key(ruff_python_ast::ExprRef::from(node.value.as_ref()), source, out);
            out.push(')');
        }
        ruff_python_ast::ExprRef::If(node) => {
            out.push_str("If(");
            write_expr_key(ruff_python_ast::ExprRef::from(node.test.as_ref()), source, out);
            out.push('?');
            write_expr_key(ruff_python_ast::ExprRef::from(node.body.as_ref()), source, out);
            out.push(':');
            write_expr_key(ruff_python_ast::ExprRef::from(node.orelse.as_ref()), source, out);
            out.push(')');
        }
        ruff_python_ast::ExprRef::Await(node) => {
            out.push_str("Await(");
            write_expr_key(ruff_python_ast::ExprRef::from(node.value.as_ref()), source, out);
            out.push(')');
        }
        ruff_python_ast::ExprRef::Named(node) => {
            out.push_str("Named(");
            write_expr_key(ruff_python_ast::ExprRef::from(node.target.as_ref()), source, out);
            out.push_str(":=");
            write_expr_key(ruff_python_ast::ExprRef::from(node.value.as_ref()), source, out);
            out.push(')');
        }
        ruff_python_ast::ExprRef::Yield(node) => {
            out.push_str("Yield(");
            if let Some(val) = &node.value {
                write_expr_key(ruff_python_ast::ExprRef::from(val.as_ref()), source, out);
            }
            out.push(')');
        }
        ruff_python_ast::ExprRef::YieldFrom(node) => {
            out.push_str("YieldFrom(");
            write_expr_key(ruff_python_ast::ExprRef::from(node.value.as_ref()), source, out);
            out.push(')');
        }
        ruff_python_ast::ExprRef::Lambda(_)
        | ruff_python_ast::ExprRef::ListComp(_)
        | ruff_python_ast::ExprRef::SetComp(_)
        | ruff_python_ast::ExprRef::DictComp(_)
        | ruff_python_ast::ExprRef::Generator(_)
        | ruff_python_ast::ExprRef::FString(_)
        | ruff_python_ast::ExprRef::TString(_)
        | ruff_python_ast::ExprRef::IpyEscapeCommand(_) => {
            let start = usize::from(expr.range().start());
            let end = usize::from(expr.range().end());
            out.push_str("Raw(");
            out.push_str(source.get(start..end).unwrap_or_default());
            out.push(')');
        }
    }
}
