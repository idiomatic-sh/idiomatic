//! Wire-shape conversions between `ruff_python_parser` / `ruff_python_ast` and Ryo's Python vocabulary.

use super::constants::{PYPROJECT_NAME, PYPROJECT_SUFFIX, STUB_EXTENSION, UNREADABLE_BYTE};
use super::types::{ManifestDiagnostic, ManifestFileKind, SourceText, StringContext};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use crate::settings::{PythonTargetVersion, Settings};
use pyproject_toml::PyProjectToml;
use ruff_python_ast::token::{Token as RuffToken, TokenKind};
use ruff_python_ast::{
    AnyNodeRef, BoolOp, CmpOp, NodeKind as RuffNode, Operator, PySourceType, PythonVersion,
    UnaryOp,
};
use ruff_python_parser::ParseOptions;
use ruff_text_size::Ranged as _;
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeOperator, OperatorTag};
use ryo_language::{ByteSpan, FieldCode, Flag, NameText, Offset};
use serde::Deserialize as _;
use std::borrow::Cow;
use toml::de::{DeTable, Deserializer, Error as DeError};
use unicode_normalization::UnicodeNormalization as _;

/// Wire shape pairing a native Ruff node kind with the active interpolation context.
#[derive(Clone, Copy, Debug)]
pub(super) struct RuffNodeSchema {
    /// Native Ruff AST node kind.
    pub(super) kind: RuffNode,
    /// Active f-string / t-string interpolation context.
    pub(super) strings: StringContext,
}

impl From<RuffNodeSchema> for Kind {
    fn from(schema: RuffNodeSchema) -> Self {
        map_ruff_node(schema.kind, schema.strings)
    }
}

/// Wire shape wrapping a native Ruff lexical `TokenKind`.
#[derive(Clone, Copy, Debug)]
pub(super) struct RuffTokenSchema(pub(super) TokenKind);

impl From<RuffTokenSchema> for Kind {
    fn from(schema: RuffTokenSchema) -> Self {
        token_kind(schema.0)
    }
}

/// Wire shape pairing a file path and target Python settings for `ParseOptions` conversion.
#[derive(Clone, Copy, Debug)]
pub(super) struct ParseInputSchema<'a> {
    /// Logical source file name.
    pub(super) file: NameText<'a>,
    /// Target Python version settings.
    pub(super) settings: Settings,
}

impl From<ParseInputSchema<'_>> for ParseOptions {
    fn from(schema: ParseInputSchema<'_>) -> Self {
        parse_options(schema.file, schema.settings)
    }
}

/// Normalize a Python identifier to NFKC per PEP 3131, borrowing ASCII directly.
pub(super) fn nfkc_ident(name: &str) -> Cow<'_, str> {
    if name.is_ascii() {
        Cow::Borrowed(name)
    } else {
        Cow::Owned(name.nfkc().collect())
    }
}

/// Map provider target-version settings onto Ruff's `PythonVersion`.
pub(super) const fn python_version(settings: Settings) -> PythonVersion {
    match settings.target_version() {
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
    }
}

/// Map Python file name and provider settings onto Ruff `ParseOptions`.
pub(super) fn parse_options(file: NameText<'_>, settings: Settings) -> ParseOptions {
    let source_type = if file.0.as_bytes().ends_with(STUB_EXTENSION.as_bytes()) {
        PySourceType::Stub
    } else {
        PySourceType::Python
    };
    ParseOptions::from(source_type).with_target_version(python_version(settings))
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
    Kind::from(RuffNodeSchema {
        kind: node.kind(),
        strings,
    })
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
pub(super) fn node_operator(node: AnyNodeRef<'_>, tokens: &[RuffToken]) -> NodeOperator {
    let OperatorTag::Kind(kind) = operator_tag(node) else {
        return NodeOperator::Absent;
    };
    let (lo, hi) = if let AnyNodeRef::ExprBinOp(expr) = node {
        (expr.left.end().to_u32(), expr.right.start().to_u32())
    } else if let AnyNodeRef::StmtAugAssign(stmt) = node {
        (stmt.target.end().to_u32(), stmt.value.start().to_u32())
    } else if let AnyNodeRef::ExprUnaryOp(expr) = node {
        (expr.start().to_u32(), expr.operand.start().to_u32())
    } else if let AnyNodeRef::ExprBoolOp(expr) = node {
        let Some((first, second)) = expr.values.first().zip(expr.values.get(1)) else {
            return NodeOperator::Absent;
        };
        (first.end().to_u32(), second.start().to_u32())
    } else if let AnyNodeRef::ExprCompare(expr) = node {
        let Some((left, first_cmp)) = expr.operands.first().zip(expr.operands.get(1)) else {
            return NodeOperator::Absent;
        };
        (left.end().to_u32(), first_cmp.start().to_u32())
    } else {
        return NodeOperator::Absent;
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
            return NodeOperator::Present {
                kind,
                field: FieldCode::NO_FIELD,
                span: ByteSpan {
                    start: Offset::from(t_start),
                    end: Offset::from(t_end),
                },
            };
        }
    }
    NodeOperator::Absent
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

/// Whether `node` is guaranteed to have zero direct child AST productions.
#[inline]
pub(super) const fn is_leaf(node: AnyNodeRef<'_>) -> Flag {
    if matches!(
        node,
        AnyNodeRef::ExprName(_)
            | AnyNodeRef::ExprNumberLiteral(_)
            | AnyNodeRef::ExprBooleanLiteral(_)
            | AnyNodeRef::ExprNoneLiteral(_)
            | AnyNodeRef::ExprEllipsisLiteral(_)
            | AnyNodeRef::StmtPass(_)
            | AnyNodeRef::StmtBreak(_)
            | AnyNodeRef::StmtContinue(_)
            | AnyNodeRef::Identifier(_)
            | AnyNodeRef::StringLiteral(_)
            | AnyNodeRef::BytesLiteral(_)
            | AnyNodeRef::InterpolatedStringLiteralElement(_)
            | AnyNodeRef::PatternMatchSingleton(_)
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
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

/// Classify whether an input path is a Python `pyproject.toml` package manifest.
pub(super) fn classify_manifest_file(file: NameText<'_>) -> ManifestFileKind {
    if file.0 == PYPROJECT_NAME || file.0.ends_with(PYPROJECT_SUFFIX) {
        ManifestFileKind::PyProject
    } else {
        ManifestFileKind::PythonSource
    }
}

/// Validate a `pyproject.toml` document against TOML syntax and the PEP 621 schema.
pub(super) fn validate_pyproject(source: SourceText<'_>) -> ManifestDiagnostic {
    let document = match DeTable::parse(source.0) {
        Ok(doc) => doc,
        Err(err) => return manifest_error_span(source, &err),
    };
    match PyProjectToml::deserialize(Deserializer::from(document)) {
        Ok(parsed) => {
            drop(parsed);
            ManifestDiagnostic::Valid
        }
        Err(err) => manifest_error_span(source, &err),
    }
}

/// Extract a valid byte span from a TOML parse or PEP 621 deserialization error.
fn manifest_error_span(source: SourceText<'_>, err: &DeError) -> ManifestDiagnostic {
    let Some(range) = err.span() else {
        return ManifestDiagnostic::Invalid(ByteSpan {
            start: Offset::from(0),
            end: Offset::from(0),
        });
    };
    if range.start <= range.end
        && source.0.get(range.clone()).is_some()
        && let (Ok(start), Ok(end)) = (u32::try_from(range.start), u32::try_from(range.end))
    {
        return ManifestDiagnostic::Invalid(ByteSpan {
            start: Offset::from(start),
            end: Offset::from(end),
        });
    }
    ManifestDiagnostic::Invalid(ByteSpan {
        start: Offset::from(0),
        end: Offset::from(0),
    })
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
