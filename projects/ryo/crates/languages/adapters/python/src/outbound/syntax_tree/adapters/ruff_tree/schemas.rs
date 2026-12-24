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
    let child_strings = if parent.ast.kind() == RuffNode::ExprFString {
        StringContext::Formatted
    } else if parent.ast.kind() == RuffNode::ExprTString {
        StringContext::Template
    } else {
        parent.strings
    };

    if let AnyNodeRef::InterpolatedElement(element) = parent.ast {
        out.push(PyNode {
            ast: AnyNodeRef::from(element.expression.as_ref()),
            parent: ParentNode::Node(parent.ast),
            field: Field::Value,
            field_code: nodes.field_code(Field::Value),
            strings: child_strings,
        });
        if let Some(spec) = &element.format_spec {
            out.push(PyNode {
                ast: AnyNodeRef::InterpolatedStringFormatSpec(spec.as_ref()),
                parent: ParentNode::Node(parent.ast),
                field: Field::FormatSpec,
                field_code: nodes.field_code(Field::FormatSpec),
                strings: child_strings,
            });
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
        out.push(PyNode {
            ast: child,
            parent: ParentNode::Node(parent.ast),
            field,
            field_code: nodes.field_code(field),
            strings: child_strings,
        });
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

/// Collect top-level and nested Python `import` / `from ... import` aliases lazily for `QualifiedName`.
pub(super) fn collect_imports(
    module: &ruff_python_ast::Mod,
) -> std::collections::HashMap<Box<str>, Box<str>> {
    let mut map = std::collections::HashMap::new();
    if let ruff_python_ast::Mod::Module(body) = module {
        collect_stmt_imports(&body.body, &mut map);
    }
    map
}

/// Walk Python statement lists recording import bindings (`import a.b as c`, `from a import b as c`).
fn collect_stmt_imports(
    stmts: &[ruff_python_ast::Stmt],
    map: &mut std::collections::HashMap<Box<str>, Box<str>>,
) {
    for stmt in stmts {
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
                let _prev = map.insert(local.into(), resolved.into());
            }
        } else if let ruff_python_ast::Stmt::ImportFrom(imp) = stmt {
            if imp.level != 0 {
                continue;
            }
            let Some(module) = imp.module.as_ref() else {
                continue;
            };
            for alias in &imp.names {
                let name = alias.name.as_str();
                if name == "*" {
                    continue;
                }
                let local = alias
                    .asname
                    .as_ref()
                    .map_or(name, ruff_python_ast::Identifier::as_str);
                let full = format!("{}.{name}", module.as_str());
                let _prev = map.insert(local.into(), full.into_boxed_str());
            }
        } else if let ruff_python_ast::Stmt::If(node) = stmt {
            collect_stmt_imports(&node.body, map);
            for clause in &node.elif_else_clauses {
                collect_stmt_imports(&clause.body, map);
            }
        } else if let ruff_python_ast::Stmt::Try(node) = stmt {
            collect_stmt_imports(&node.body, map);
            for handler in &node.handlers {
                let ruff_python_ast::ExceptHandler::ExceptHandler(inner) = handler;
                collect_stmt_imports(&inner.body, map);
            }
            collect_stmt_imports(&node.orelse, map);
            collect_stmt_imports(&node.finalbody, map);
        } else {
            // Other statements do not declare module-level import aliases.
        }
    }
}

/// Resolve `SyntaxProperty::QualifiedName` for a Python `Name` or dotted `Attribute` expression.
pub(super) fn qualified_name_fact(
    node: AnyNodeRef<'_>,
    imports: &std::collections::HashMap<Box<str>, Box<str>>,
) -> SyntaxValue {
    let mut parts: Vec<&str> = Vec::new();
    let root = if let AnyNodeRef::ExprName(name) = node {
        name.id.as_str()
    } else if let AnyNodeRef::ExprAttribute(attr) = node {
        parts.push(attr.attr.as_str());
        let mut cur = attr.value.as_ref();
        loop {
            if let ruff_python_ast::Expr::Name(name) = cur {
                break name.id.as_str();
            }
            if let ruff_python_ast::Expr::Attribute(inner) = cur {
                parts.push(inner.attr.as_str());
                cur = inner.value.as_ref();
                continue;
            }
            return SyntaxValue::Absent;
        }
    } else {
        return SyntaxValue::Absent;
    };
    let head = imports.get(root).map_or(root, Box::as_ref);
    if parts.is_empty() {
        return SyntaxValue::Text(head.to_owned());
    }
    parts.reverse();
    let mut out =
        String::with_capacity(head.len() + parts.iter().map(|part| part.len() + 1).sum::<usize>());
    out.push_str(head);
    for part in parts {
        out.push('.');
        out.push_str(part);
    }
    SyntaxValue::Text(out)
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
        SyntaxProperty::QualifiedName
        | SyntaxProperty::ExpressionKey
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

/// Static identifier name carried directly by a Python AST node.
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
    Ok(SyntaxValue::Text(text.to_owned()))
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
        Ok(SyntaxValue::Text(decoded))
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
        return Ok(SyntaxValue::Text(raw.to_owned()));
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
fn expression_pure(node: AnyNodeRef<'_>) -> Result<SyntaxValue, FactMiss> {
    struct PurityVisitor {
        impure: Flag,
    }
    impl<'a> SourceOrderVisitor<'a> for PurityVisitor {
        fn enter_node(&mut self, child: AnyNodeRef<'a>) -> TraversalSignal {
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
    node.visit_source_order(&mut visitor);
    Ok(SyntaxValue::Number(
        i64::from(matches!(visitor.impure, Flag::Lowered)).into(),
    ))
}
