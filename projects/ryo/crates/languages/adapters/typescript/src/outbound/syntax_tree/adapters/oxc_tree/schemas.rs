//! Pure Oxc-to-`ESTree` grammar projection and exhaustive lexical classifiers.

use super::constants::{
    COMMONJS_EXTENSION, JSX_EXTENSION, MODULE_EXTENSION, PLAIN_EXTENSION,
    SCRIPT_COMMONJS_EXTENSION, SCRIPT_EXTENSION, SCRIPT_JSX_EXTENSION, SCRIPT_MODULE_EXTENSION,
};
use super::types::{LexicalContext, OxcKind, OxcNode};
use crate::domain::extras::types::Extra;
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Dialect, Kind, ScriptPath};
use crate::domain::tokens::types::Token;
use oxc_ast::AstKind;
use oxc_ast::ast::{ClassType, Comment, FunctionType, Program, TSAccessibility};
use oxc_parser::{Kind as Lexeme, ParseOptions};
use oxc_span::{GetSpan as _, SourceType, Span};
use ryo_language::author::types::SourcePath;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeOperator, OperatorTag};
use ryo_language::{ByteSpan, FieldCode, NameText, Offset};

/// Whether an `AstKind` emits an `ESTree` node or is a transparent Oxc wrapper.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NodeFormSchema {
    /// Emitted `ESTree` node kind.
    Emit(Node),
    /// Transparent wrapper omitted from `ESTree`.
    Transparent,
}

impl From<AstKind<'_>> for NodeFormSchema {
    fn from(kind: AstKind<'_>) -> Self {
        map_node_kind(kind)
    }
}

/// Convert an Oxc `Span` to a `ByteSpan`.
#[inline]
pub(super) fn byte_span(span: Span) -> ByteSpan {
    ByteSpan {
        start: span.start.into(),
        end: span.end.into(),
    }
}

/// Omit parenthesized wrapper nodes from the `ESTree` grammar.
pub(super) fn parse_options() -> ParseOptions {
    ParseOptions {
        preserve_parens: false,
        ..ParseOptions::default()
    }
}

/// Resolve the TypeScript/JavaScript `Dialect` for a file path.
pub(super) fn dialect_of(file: NameText<'_>) -> Result<Dialect, WalkError> {
    Option::from(ScriptPath(SourcePath::from(<&str>::from(file)))).ok_or(WalkError::Unsupported)
}

/// Resolve Oxc's `SourceType` from a `Dialect`, enabling JSX on JavaScript files.
pub(super) fn source_type_of(dialect: Dialect) -> Result<SourceType, WalkError> {
    let (extension, declarations) = match dialect {
        Dialect::TypeScript => (PLAIN_EXTENSION, false),
        Dialect::Tsx => (JSX_EXTENSION, false),
        Dialect::Module => (MODULE_EXTENSION, false),
        Dialect::CommonJs => (COMMONJS_EXTENSION, false),
        Dialect::Declarations => (PLAIN_EXTENSION, true),
        Dialect::ModuleDeclarations => (MODULE_EXTENSION, true),
        Dialect::CommonJsDeclarations => (COMMONJS_EXTENSION, true),
        Dialect::JavaScript => (SCRIPT_EXTENSION, false),
        Dialect::Jsx => (SCRIPT_JSX_EXTENSION, false),
        Dialect::JavaScriptModule => (SCRIPT_MODULE_EXTENSION, false),
        Dialect::JavaScriptCommonJs => (SCRIPT_COMMONJS_EXTENSION, false),
    };
    let source = SourceType::from_extension(extension)
        .map_err(|_error| WalkError::Unsupported)?
        .with_typescript_definition(declarations);
    Ok(if source.is_typescript() {
        source
    } else {
        source.with_jsx(true)
    })
}

/// Root `OxcNode` for a parsed program.
pub(super) fn root_node<'ast>(program: &'ast Program<'ast>, length: Offset) -> OxcNode<'ast> {
    OxcNode {
        kind: OxcKind::Native(AstKind::Program(program)),
        node: Node::Program,
        field: FieldCode::from(Field::None),
        span: ByteSpan {
            start: 0_u32.into(),
            end: length,
        },
        context: LexicalContext::Normal,
    }
}

/// Strip delimiters and trailing CR from a comment for comment-directive matching.
pub(super) fn raw_comment(comment: &Comment, source: &str) -> RawComment {
    let mut body = comment.content_span();
    if body.source_text(source).ends_with('\r') {
        body.end -= 1;
    }
    RawComment {
        span: byte_span(comment.span),
        body: byte_span(body),
    }
}

/// Split unlexed bytes at transitions between ECMAScript whitespace and error text.
pub(super) fn gap(source: &str, range: Span) -> (Span, Extra) {
    let bytes = range.source_text(source);
    let is_space = |ch: char| char::is_whitespace(ch) || matches!(ch, '\u{feff}' | '\u{200b}');
    let whitespace = bytes.starts_with(is_space);
    let len = bytes
        .find(|ch| is_space(ch) != whitespace)
        .unwrap_or(bytes.len());
    let end = range.start + u32::try_from(len).unwrap_or(u32::MAX);
    (
        Span::new(range.start, end),
        if whitespace {
            Extra::Whitespace
        } else {
            Extra::Error
        },
    )
}

/// Exhaustively map every `oxc_parser::Kind` variant into `Kind` (zero wildcards, zero fallback).
macro_rules! map_lexeme_kind {
    ($kind:expr) => {
        match $kind {
            Lexeme::Eof | Lexeme::Undetermined => Ok(Kind::Extra(Extra::Error)),
            Lexeme::Skip => Ok(Kind::Extra(Extra::Whitespace)),
            Lexeme::HashbangComment => Ok(Kind::Extra(Extra::Hashbang)),
            Lexeme::True | Lexeme::False => Ok(Kind::Token(Token::Boolean)),
            Lexeme::Null => Ok(Kind::Token(Token::Null)),
            Lexeme::Str => Ok(Kind::Token(Token::String)),
            Lexeme::RegExp => Ok(Kind::Token(Token::RegularExpression)),
            Lexeme::NoSubstitutionTemplate
            | Lexeme::TemplateHead
            | Lexeme::TemplateMiddle
            | Lexeme::TemplateTail => Ok(Kind::Token(Token::Template)),
            Lexeme::PrivateIdentifier => Ok(Kind::Token(Token::PrivateIdentifier)),
            Lexeme::JSXText => Ok(Kind::Token(Token::JsxText)),
            Lexeme::Decimal
            | Lexeme::Float
            | Lexeme::Binary
            | Lexeme::Octal
            | Lexeme::Hex
            | Lexeme::PositiveExponential
            | Lexeme::NegativeExponential
            | Lexeme::DecimalBigInt
            | Lexeme::BinaryBigInt
            | Lexeme::OctalBigInt
            | Lexeme::HexBigInt => Ok(Kind::Token(Token::Numeric)),
            Lexeme::Break
            | Lexeme::Case
            | Lexeme::Catch
            | Lexeme::Class
            | Lexeme::Const
            | Lexeme::Continue
            | Lexeme::Debugger
            | Lexeme::Default
            | Lexeme::Delete
            | Lexeme::Do
            | Lexeme::Else
            | Lexeme::Enum
            | Lexeme::Export
            | Lexeme::Extends
            | Lexeme::Finally
            | Lexeme::For
            | Lexeme::Function
            | Lexeme::If
            | Lexeme::Import
            | Lexeme::In
            | Lexeme::Instanceof
            | Lexeme::New
            | Lexeme::Return
            | Lexeme::Super
            | Lexeme::Switch
            | Lexeme::This
            | Lexeme::Throw
            | Lexeme::Try
            | Lexeme::Typeof
            | Lexeme::Var
            | Lexeme::Void
            | Lexeme::While
            | Lexeme::With
            | Lexeme::Implements
            | Lexeme::Interface
            | Lexeme::Let
            | Lexeme::Package
            | Lexeme::Private
            | Lexeme::Protected
            | Lexeme::Public
            | Lexeme::Static
            | Lexeme::Yield => Ok(Kind::Token(Token::Keyword)),
            Lexeme::Ident
            | Lexeme::Await
            | Lexeme::Async
            | Lexeme::From
            | Lexeme::Get
            | Lexeme::Meta
            | Lexeme::Of
            | Lexeme::Set
            | Lexeme::Target
            | Lexeme::Accessor
            | Lexeme::Source
            | Lexeme::Defer
            | Lexeme::Abstract
            | Lexeme::As
            | Lexeme::Asserts
            | Lexeme::Assert
            | Lexeme::Any
            | Lexeme::Boolean
            | Lexeme::Constructor
            | Lexeme::Declare
            | Lexeme::Infer
            | Lexeme::Intrinsic
            | Lexeme::Is
            | Lexeme::KeyOf
            | Lexeme::Module
            | Lexeme::Namespace
            | Lexeme::Never
            | Lexeme::Out
            | Lexeme::Readonly
            | Lexeme::Require
            | Lexeme::Number
            | Lexeme::Object
            | Lexeme::Satisfies
            | Lexeme::String
            | Lexeme::Symbol
            | Lexeme::Type
            | Lexeme::Undefined
            | Lexeme::Unique
            | Lexeme::Using
            | Lexeme::Unknown
            | Lexeme::Global
            | Lexeme::BigInt
            | Lexeme::Override => Ok(Kind::Token(Token::Identifier)),
            Lexeme::Amp
            | Lexeme::Amp2
            | Lexeme::Amp2Eq
            | Lexeme::AmpEq
            | Lexeme::Bang
            | Lexeme::Caret
            | Lexeme::CaretEq
            | Lexeme::Colon
            | Lexeme::Comma
            | Lexeme::Dot
            | Lexeme::Dot3
            | Lexeme::Eq
            | Lexeme::Eq2
            | Lexeme::Eq3
            | Lexeme::GtEq
            | Lexeme::LAngle
            | Lexeme::LBrack
            | Lexeme::LCurly
            | Lexeme::LParen
            | Lexeme::LtEq
            | Lexeme::Minus
            | Lexeme::Minus2
            | Lexeme::MinusEq
            | Lexeme::Neq
            | Lexeme::Neq2
            | Lexeme::Percent
            | Lexeme::PercentEq
            | Lexeme::Pipe
            | Lexeme::Pipe2
            | Lexeme::Pipe2Eq
            | Lexeme::PipeEq
            | Lexeme::Plus
            | Lexeme::Plus2
            | Lexeme::PlusEq
            | Lexeme::Question
            | Lexeme::Question2
            | Lexeme::Question2Eq
            | Lexeme::QuestionDot
            | Lexeme::RAngle
            | Lexeme::RBrack
            | Lexeme::RCurly
            | Lexeme::RParen
            | Lexeme::Semicolon
            | Lexeme::ShiftLeft
            | Lexeme::ShiftLeftEq
            | Lexeme::ShiftRight
            | Lexeme::ShiftRight3
            | Lexeme::ShiftRight3Eq
            | Lexeme::ShiftRightEq
            | Lexeme::Slash
            | Lexeme::SlashEq
            | Lexeme::Star
            | Lexeme::Star2
            | Lexeme::Star2Eq
            | Lexeme::StarEq
            | Lexeme::Tilde
            | Lexeme::Arrow
            | Lexeme::At => Ok(Kind::Token(Token::Punctuator)),
            unknown => Err(unknown),
        }
    };
}

/// Exhaustively classify every known Oxc parser lexeme, failing loudly with `Err(unknown)` on future variants.
pub(super) const fn token_kind(kind: Lexeme) -> Result<Kind, Lexeme> {
    map_lexeme_kind!(kind)
}

/// Refine tokens whose `ESTree` lexical kind depends on their syntactic context.
pub(super) const fn lexical_kind(context: LexicalContext, kind: Kind) -> Kind {
    let Kind::Token(token) = kind else {
        return kind;
    };
    let refined = match (context, token) {
        (LexicalContext::JsxName, Token::Identifier | Token::Keyword) => Token::JsxIdentifier,
        (LexicalContext::JsxString, Token::String) => Token::JsxText,
        (LexicalContext::ImportOptions, Token::Identifier) => Token::Keyword,
        (LexicalContext::Identifier, Token::Keyword | Token::Boolean | Token::Null) => {
            Token::Identifier
        }
        (
            LexicalContext::Normal
            | LexicalContext::JsxName
            | LexicalContext::JsxString
            | LexicalContext::ImportOptions
            | LexicalContext::Identifier,
            other,
        ) => other,
    };
    Kind::Token(refined)
}

/// Record `base` and every contextual refinement `lexical_kind` can emit for it into `mask`.
pub(super) fn mark_possible_lexical_kinds(
    mask: &mut ryo_language::walk::concepts::syntax_tree::schema::KindMask,
    base: Kind,
) {
    const ALL_CONTEXTS: [LexicalContext; 5] = [
        LexicalContext::Normal,
        LexicalContext::JsxName,
        LexicalContext::JsxString,
        LexicalContext::ImportOptions,
        LexicalContext::Identifier,
    ];
    for context in ALL_CONTEXTS {
        mask.insert(syntax_types::kind_bits(lexical_kind(context, base)));
    }
}

/// Find the exact byte span of `needle` inside `lo..hi`, skipping whitespace, `)`, and comments.
fn find_operator_span(source: &str, lo: u32, hi: u32, needle: &str) -> Option<ByteSpan> {
    let start_idx = usize::try_from(lo).ok()?;
    let end_idx = usize::try_from(hi).ok()?;
    if start_idx > end_idx || end_idx > source.len() {
        return None;
    }
    let mut pos = start_idx;
    while pos < end_idx {
        let rest = source.get(pos..end_idx)?;
        if let Some(after_line) = rest.strip_prefix("//") {
            let advance = after_line
                .find(['\n', '\r', '\u{2028}', '\u{2029}'])
                .map_or(rest.len(), |idx| 2 + idx + 1);
            pos += advance;
        } else if let Some(after_block) = rest.strip_prefix("/*") {
            let advance = after_block.find("*/").map_or(rest.len(), |idx| 2 + idx + 2);
            pos += advance;
        } else if let Some(ch) = rest.chars().next()
            && (ch.is_whitespace() || ch == ')')
        {
            pos += ch.len_utf8();
        } else {
            break;
        }
    }
    let rest = source.get(pos..end_idx)?;
    if rest.starts_with(needle) {
        let op_start = u32::try_from(pos).ok()?;
        let op_end = u32::try_from(pos + needle.len()).ok()?;
        Some(ByteSpan {
            start: op_start.into(),
            end: op_end.into(),
        })
    } else {
        None
    }
}

/// Extract the direct operator token metadata in O(1) directly from native Oxc AST nodes.
pub(super) fn node_operator(kind: OxcKind<'_>, source: &str) -> NodeOperator {
    let OxcKind::Native(native) = kind else {
        return NodeOperator::Absent;
    };
    let (token, lo, hi, needle) = if let AstKind::BinaryExpression(expr) = native {
        (
            if expr.operator.is_keyword() {
                Token::Keyword
            } else {
                Token::Punctuator
            },
            expr.left.span().end,
            expr.right.span().start,
            expr.operator.as_str(),
        )
    } else if let AstKind::PrivateInExpression(expr) = native {
        (
            Token::Keyword,
            expr.left.span.end,
            expr.right.span().start,
            "in",
        )
    } else if let AstKind::LogicalExpression(expr) = native {
        (
            Token::Punctuator,
            expr.left.span().end,
            expr.right.span().start,
            expr.operator.as_str(),
        )
    } else if let AstKind::AssignmentExpression(expr) = native {
        (
            Token::Punctuator,
            expr.left.span().end,
            expr.right.span().start,
            expr.operator.as_str(),
        )
    } else if let AstKind::UnaryExpression(expr) = native {
        (
            if expr.operator.is_keyword() {
                Token::Keyword
            } else {
                Token::Punctuator
            },
            expr.span.start,
            expr.argument.span().start,
            expr.operator.as_str(),
        )
    } else if let AstKind::UpdateExpression(expr) = native {
        let (lo, hi) = if expr.prefix {
            (expr.span.start, expr.argument.span().start)
        } else {
            (expr.argument.span().end, expr.span.end)
        };
        (Token::Punctuator, lo, hi, expr.operator.as_str())
    } else {
        return NodeOperator::Absent;
    };
    match find_operator_span(source, lo, hi, needle) {
        Some(span) => NodeOperator::Present {
            kind: syntax_types::kind_bits(Kind::Token(token)),
            field: FieldCode::from(Field::Operator),
            span,
        },
        None => NodeOperator::Absent,
    }
}

/// Closed operator/modifier tag for a node handle (zero raw `u16` sentinel).
pub(super) fn operator_tag(kind: OxcKind<'_>) -> OperatorTag {
    let vis = |access| match access {
        TSAccessibility::Private => Node::TSPrivateKeyword,
        TSAccessibility::Protected => Node::TSProtectedKeyword,
        TSAccessibility::Public => Node::TSPublicKeyword,
    };
    let tag = |entry: Kind| OperatorTag::Kind(syntax_types::kind_bits(entry));
    let OxcKind::Native(native) = kind else {
        return OperatorTag::Absent;
    };
    if let AstKind::BinaryExpression(expr) = native {
        return if expr.operator.is_keyword() {
            tag(Kind::Token(Token::Keyword))
        } else {
            tag(Kind::Token(Token::Punctuator))
        };
    }
    if let AstKind::UnaryExpression(expr) = native {
        return if expr.operator.is_keyword() {
            tag(Kind::Token(Token::Keyword))
        } else {
            tag(Kind::Token(Token::Punctuator))
        };
    }
    if let AstKind::VariableDeclaration(decl) = native {
        return if decl.declare {
            tag(Kind::Node(Node::TSDeclareKeyword))
        } else {
            tag(Kind::Token(Token::Keyword))
        };
    }
    if matches!(native, AstKind::PrivateInExpression(_)) {
        return tag(Kind::Token(Token::Keyword));
    }
    if matches!(
        native,
        AstKind::LogicalExpression(_)
            | AstKind::UpdateExpression(_)
            | AstKind::AssignmentExpression(_)
    ) {
        return tag(Kind::Token(Token::Punctuator));
    }
    if let AstKind::Function(func) = native {
        return if func.declare {
            tag(Kind::Node(Node::TSDeclareKeyword))
        } else if func.r#async {
            tag(Kind::Node(Node::TSAsyncKeyword))
        } else if func.generator {
            tag(Kind::Token(Token::Punctuator))
        } else {
            OperatorTag::Absent
        };
    }
    if let AstKind::ArrowFunctionExpression(func) = native {
        return if func.r#async {
            tag(Kind::Node(Node::TSAsyncKeyword))
        } else {
            OperatorTag::Absent
        };
    }
    if let AstKind::Class(class) = native {
        return if class.declare {
            tag(Kind::Node(Node::TSDeclareKeyword))
        } else if class.r#abstract {
            tag(Kind::Node(Node::TSAbstractKeyword))
        } else {
            OperatorTag::Absent
        };
    }
    if let AstKind::MethodDefinition(method) = native {
        return if method.r#static {
            tag(Kind::Node(Node::TSStaticKeyword))
        } else {
            method
                .accessibility
                .map_or(OperatorTag::Absent, |access| tag(Kind::Node(vis(access))))
        };
    }
    if let AstKind::PropertyDefinition(prop) = native {
        return if prop.r#static {
            tag(Kind::Node(Node::TSStaticKeyword))
        } else if prop.readonly {
            tag(Kind::Node(Node::TSReadonlyKeyword))
        } else if prop.declare {
            tag(Kind::Node(Node::TSDeclareKeyword))
        } else {
            prop.accessibility
                .map_or(OperatorTag::Absent, |access| tag(Kind::Node(vis(access))))
        };
    }
    if matches!(
        native,
        AstKind::ExportNamedDeclaration(_)
            | AstKind::ExportAllDeclaration(_)
            | AstKind::ExportDefaultDeclaration(_)
    ) {
        return tag(Kind::Node(Node::TSExportKeyword));
    }
    OperatorTag::Absent
}

/// Exhaustive Oxc-to-`ESTree` kind mapping across all 189 `AstKind` variants (zero wildcards).
macro_rules! map_ast_kind {
    ($kind:expr) => {
        match $kind {
            AstKind::Program(_) => NodeFormSchema::Emit(Node::Program),
            AstKind::IdentifierName(_)
            | AstKind::IdentifierReference(_)
            | AstKind::BindingIdentifier(_)
            | AstKind::LabelIdentifier(_)
            | AstKind::TSThisParameter(_)
            | AstKind::TSIndexSignatureName(_) => NodeFormSchema::Emit(Node::Identifier),
            AstKind::ThisExpression(_) => NodeFormSchema::Emit(Node::ThisExpression),
            AstKind::ArrayExpression(_) => NodeFormSchema::Emit(Node::ArrayExpression),
            AstKind::Elision(_)
            | AstKind::ParenthesizedExpression(_)
            | AstKind::Hashbang(_)
            | AstKind::CatchParameter(_)
            | AstKind::FormalParameters(_)
            | AstKind::FormalParameter(_)
            | AstKind::WithClause(_)
            | AstKind::V8IntrinsicExpression(_)
            | AstKind::TSParenthesizedType(_)
            | AstKind::JSDocNullableType(_)
            | AstKind::JSDocNonNullableType(_)
            | AstKind::JSDocUnknownType(_) => NodeFormSchema::Transparent,
            AstKind::ObjectExpression(_) => NodeFormSchema::Emit(Node::ObjectExpression),
            AstKind::ObjectProperty(_)
            | AstKind::AssignmentTargetPropertyIdentifier(_)
            | AstKind::AssignmentTargetPropertyProperty(_)
            | AstKind::BindingProperty(_) => NodeFormSchema::Emit(Node::Property),
            AstKind::TemplateLiteral(_) => NodeFormSchema::Emit(Node::TemplateLiteral),
            AstKind::TaggedTemplateExpression(_) => {
                NodeFormSchema::Emit(Node::TaggedTemplateExpression)
            }
            AstKind::TemplateElement(_) => NodeFormSchema::Emit(Node::TemplateElement),
            AstKind::ComputedMemberExpression(_)
            | AstKind::StaticMemberExpression(_)
            | AstKind::PrivateFieldExpression(_) => NodeFormSchema::Emit(Node::MemberExpression),
            AstKind::CallExpression(_) => NodeFormSchema::Emit(Node::CallExpression),
            AstKind::NewExpression(_) => NodeFormSchema::Emit(Node::NewExpression),
            AstKind::ImportMeta(_) | AstKind::NewTarget(_) => {
                NodeFormSchema::Emit(Node::MetaProperty)
            }
            AstKind::SpreadElement(_) => NodeFormSchema::Emit(Node::SpreadElement),
            AstKind::UpdateExpression(_) => NodeFormSchema::Emit(Node::UpdateExpression),
            AstKind::UnaryExpression(_) => NodeFormSchema::Emit(Node::UnaryExpression),
            AstKind::BinaryExpression(_) | AstKind::PrivateInExpression(_) => {
                NodeFormSchema::Emit(Node::BinaryExpression)
            }
            AstKind::LogicalExpression(_) => NodeFormSchema::Emit(Node::LogicalExpression),
            AstKind::ConditionalExpression(_) => NodeFormSchema::Emit(Node::ConditionalExpression),
            AstKind::AssignmentExpression(_) => NodeFormSchema::Emit(Node::AssignmentExpression),
            AstKind::ArrayAssignmentTarget(_) | AstKind::ArrayPattern(_) => {
                NodeFormSchema::Emit(Node::ArrayPattern)
            }
            AstKind::ObjectAssignmentTarget(_) | AstKind::ObjectPattern(_) => {
                NodeFormSchema::Emit(Node::ObjectPattern)
            }
            AstKind::AssignmentTargetRest(_)
            | AstKind::BindingRestElement(_)
            | AstKind::FormalParameterRest(_) => NodeFormSchema::Emit(Node::RestElement),
            AstKind::AssignmentTargetWithDefault(_) | AstKind::AssignmentPattern(_) => {
                NodeFormSchema::Emit(Node::AssignmentPattern)
            }
            AstKind::SequenceExpression(_) => NodeFormSchema::Emit(Node::SequenceExpression),
            AstKind::Super(_) => NodeFormSchema::Emit(Node::Super),
            AstKind::AwaitExpression(_) => NodeFormSchema::Emit(Node::AwaitExpression),
            AstKind::ChainExpression(_) => NodeFormSchema::Emit(Node::ChainExpression),
            AstKind::Directive(_) | AstKind::ExpressionStatement(_) => {
                NodeFormSchema::Emit(Node::ExpressionStatement)
            }
            AstKind::BlockStatement(_) | AstKind::FunctionBody(_) => {
                NodeFormSchema::Emit(Node::BlockStatement)
            }
            AstKind::VariableDeclaration(_) => NodeFormSchema::Emit(Node::VariableDeclaration),
            AstKind::VariableDeclarator(_) => NodeFormSchema::Emit(Node::VariableDeclarator),
            AstKind::EmptyStatement(_) => NodeFormSchema::Emit(Node::EmptyStatement),
            AstKind::IfStatement(_) => NodeFormSchema::Emit(Node::IfStatement),
            AstKind::DoWhileStatement(_) => NodeFormSchema::Emit(Node::DoWhileStatement),
            AstKind::WhileStatement(_) => NodeFormSchema::Emit(Node::WhileStatement),
            AstKind::ForStatement(_) => NodeFormSchema::Emit(Node::ForStatement),
            AstKind::ForInStatement(_) => NodeFormSchema::Emit(Node::ForInStatement),
            AstKind::ForOfStatement(_) => NodeFormSchema::Emit(Node::ForOfStatement),
            AstKind::ContinueStatement(_) => NodeFormSchema::Emit(Node::ContinueStatement),
            AstKind::BreakStatement(_) => NodeFormSchema::Emit(Node::BreakStatement),
            AstKind::ReturnStatement(_) => NodeFormSchema::Emit(Node::ReturnStatement),
            AstKind::WithStatement(_) => NodeFormSchema::Emit(Node::WithStatement),
            AstKind::SwitchStatement(_) => NodeFormSchema::Emit(Node::SwitchStatement),
            AstKind::SwitchCase(_) => NodeFormSchema::Emit(Node::SwitchCase),
            AstKind::LabeledStatement(_) => NodeFormSchema::Emit(Node::LabeledStatement),
            AstKind::ThrowStatement(_) => NodeFormSchema::Emit(Node::ThrowStatement),
            AstKind::TryStatement(_) => NodeFormSchema::Emit(Node::TryStatement),
            AstKind::CatchClause(_) => NodeFormSchema::Emit(Node::CatchClause),
            AstKind::DebuggerStatement(_) => NodeFormSchema::Emit(Node::DebuggerStatement),
            AstKind::Function(func) => NodeFormSchema::Emit(match func.r#type {
                FunctionType::FunctionDeclaration => Node::FunctionDeclaration,
                FunctionType::FunctionExpression => Node::FunctionExpression,
                FunctionType::TSDeclareFunction => Node::TSDeclareFunction,
                FunctionType::TSEmptyBodyFunctionExpression => Node::TSEmptyBodyFunctionExpression,
            }),
            AstKind::ArrowFunctionExpression(_) => {
                NodeFormSchema::Emit(Node::ArrowFunctionExpression)
            }
            AstKind::YieldExpression(_) => NodeFormSchema::Emit(Node::YieldExpression),
            AstKind::Class(class) => NodeFormSchema::Emit(match class.r#type {
                ClassType::ClassDeclaration => Node::ClassDeclaration,
                ClassType::ClassExpression => Node::ClassExpression,
            }),
            AstKind::ClassBody(_) => NodeFormSchema::Emit(Node::ClassBody),
            AstKind::MethodDefinition(_) => NodeFormSchema::Emit(Node::MethodDefinition),
            AstKind::PropertyDefinition(_) => NodeFormSchema::Emit(Node::PropertyDefinition),
            AstKind::PrivateIdentifier(_) => NodeFormSchema::Emit(Node::PrivateIdentifier),
            AstKind::StaticBlock(_) => NodeFormSchema::Emit(Node::StaticBlock),
            AstKind::AccessorProperty(_) => NodeFormSchema::Emit(Node::AccessorProperty),
            AstKind::ImportExpression(_) => NodeFormSchema::Emit(Node::ImportExpression),
            AstKind::ImportDeclaration(_) => NodeFormSchema::Emit(Node::ImportDeclaration),
            AstKind::ImportSpecifier(_) => NodeFormSchema::Emit(Node::ImportSpecifier),
            AstKind::ImportDefaultSpecifier(_) => {
                NodeFormSchema::Emit(Node::ImportDefaultSpecifier)
            }
            AstKind::ImportNamespaceSpecifier(_) => {
                NodeFormSchema::Emit(Node::ImportNamespaceSpecifier)
            }
            AstKind::ImportAttribute(_) => NodeFormSchema::Emit(Node::ImportAttribute),
            AstKind::ExportNamedDeclaration(_) => {
                NodeFormSchema::Emit(Node::ExportNamedDeclaration)
            }
            AstKind::ExportDefaultDeclaration(_) => {
                NodeFormSchema::Emit(Node::ExportDefaultDeclaration)
            }
            AstKind::ExportAllDeclaration(_) => NodeFormSchema::Emit(Node::ExportAllDeclaration),
            AstKind::ExportSpecifier(_) => NodeFormSchema::Emit(Node::ExportSpecifier),
            AstKind::BooleanLiteral(_)
            | AstKind::NullLiteral(_)
            | AstKind::NumericLiteral(_)
            | AstKind::StringLiteral(_)
            | AstKind::BigIntLiteral(_)
            | AstKind::RegExpLiteral(_) => NodeFormSchema::Emit(Node::Literal),
            AstKind::JSXElement(_) => NodeFormSchema::Emit(Node::JSXElement),
            AstKind::JSXOpeningElement(_) => NodeFormSchema::Emit(Node::JSXOpeningElement),
            AstKind::JSXClosingElement(_) => NodeFormSchema::Emit(Node::JSXClosingElement),
            AstKind::JSXFragment(_) => NodeFormSchema::Emit(Node::JSXFragment),
            AstKind::JSXOpeningFragment(_) => NodeFormSchema::Emit(Node::JSXOpeningFragment),
            AstKind::JSXClosingFragment(_) => NodeFormSchema::Emit(Node::JSXClosingFragment),
            AstKind::JSXNamespacedName(_) => NodeFormSchema::Emit(Node::JSXNamespacedName),
            AstKind::JSXMemberExpression(_) => NodeFormSchema::Emit(Node::JSXMemberExpression),
            AstKind::JSXExpressionContainer(_) => {
                NodeFormSchema::Emit(Node::JSXExpressionContainer)
            }
            AstKind::JSXEmptyExpression(_) => NodeFormSchema::Emit(Node::JSXEmptyExpression),
            AstKind::JSXAttribute(_) => NodeFormSchema::Emit(Node::JSXAttribute),
            AstKind::JSXSpreadAttribute(_) => NodeFormSchema::Emit(Node::JSXSpreadAttribute),
            AstKind::JSXIdentifier(_) => NodeFormSchema::Emit(Node::JSXIdentifier),
            AstKind::JSXSpreadChild(_) => NodeFormSchema::Emit(Node::JSXSpreadChild),
            AstKind::JSXText(_) => NodeFormSchema::Emit(Node::JSXText),
            AstKind::TSEnumDeclaration(_) => NodeFormSchema::Emit(Node::TSEnumDeclaration),
            AstKind::TSEnumBody(_) => NodeFormSchema::Emit(Node::TSEnumBody),
            AstKind::TSEnumMember(_) => NodeFormSchema::Emit(Node::TSEnumMember),
            AstKind::TSTypeAnnotation(_) => NodeFormSchema::Emit(Node::TSTypeAnnotation),
            AstKind::TSLiteralType(_) => NodeFormSchema::Emit(Node::TSLiteralType),
            AstKind::TSConditionalType(_) => NodeFormSchema::Emit(Node::TSConditionalType),
            AstKind::TSUnionType(_) => NodeFormSchema::Emit(Node::TSUnionType),
            AstKind::TSIntersectionType(_) => NodeFormSchema::Emit(Node::TSIntersectionType),
            AstKind::TSTypeOperator(_) => NodeFormSchema::Emit(Node::TSTypeOperator),
            AstKind::TSArrayType(_) => NodeFormSchema::Emit(Node::TSArrayType),
            AstKind::TSIndexedAccessType(_) => NodeFormSchema::Emit(Node::TSIndexedAccessType),
            AstKind::TSTupleType(_) => NodeFormSchema::Emit(Node::TSTupleType),
            AstKind::TSNamedTupleMember(_) => NodeFormSchema::Emit(Node::TSNamedTupleMember),
            AstKind::TSOptionalType(_) => NodeFormSchema::Emit(Node::TSOptionalType),
            AstKind::TSRestType(_) => NodeFormSchema::Emit(Node::TSRestType),
            AstKind::TSAnyKeyword(_) => NodeFormSchema::Emit(Node::TSAnyKeyword),
            AstKind::TSStringKeyword(_) => NodeFormSchema::Emit(Node::TSStringKeyword),
            AstKind::TSBooleanKeyword(_) => NodeFormSchema::Emit(Node::TSBooleanKeyword),
            AstKind::TSNumberKeyword(_) => NodeFormSchema::Emit(Node::TSNumberKeyword),
            AstKind::TSNeverKeyword(_) => NodeFormSchema::Emit(Node::TSNeverKeyword),
            AstKind::TSIntrinsicKeyword(_) => NodeFormSchema::Emit(Node::TSIntrinsicKeyword),
            AstKind::TSUnknownKeyword(_) => NodeFormSchema::Emit(Node::TSUnknownKeyword),
            AstKind::TSNullKeyword(_) => NodeFormSchema::Emit(Node::TSNullKeyword),
            AstKind::TSUndefinedKeyword(_) => NodeFormSchema::Emit(Node::TSUndefinedKeyword),
            AstKind::TSVoidKeyword(_) => NodeFormSchema::Emit(Node::TSVoidKeyword),
            AstKind::TSSymbolKeyword(_) => NodeFormSchema::Emit(Node::TSSymbolKeyword),
            AstKind::TSThisType(_) => NodeFormSchema::Emit(Node::TSThisType),
            AstKind::TSObjectKeyword(_) => NodeFormSchema::Emit(Node::TSObjectKeyword),
            AstKind::TSBigIntKeyword(_) => NodeFormSchema::Emit(Node::TSBigIntKeyword),
            AstKind::TSTypeReference(_) => NodeFormSchema::Emit(Node::TSTypeReference),
            AstKind::TSQualifiedName(_) | AstKind::TSImportTypeQualifiedName(_) => {
                NodeFormSchema::Emit(Node::TSQualifiedName)
            }
            AstKind::TSTypeParameterInstantiation(_) => {
                NodeFormSchema::Emit(Node::TSTypeParameterInstantiation)
            }
            AstKind::TSTypeParameter(_) => NodeFormSchema::Emit(Node::TSTypeParameter),
            AstKind::TSTypeParameterDeclaration(_) => {
                NodeFormSchema::Emit(Node::TSTypeParameterDeclaration)
            }
            AstKind::TSTypeAliasDeclaration(_) => {
                NodeFormSchema::Emit(Node::TSTypeAliasDeclaration)
            }
            AstKind::TSClassImplements(_) => NodeFormSchema::Emit(Node::TSClassImplements),
            AstKind::TSInterfaceDeclaration(_) => {
                NodeFormSchema::Emit(Node::TSInterfaceDeclaration)
            }
            AstKind::TSInterfaceBody(_) => NodeFormSchema::Emit(Node::TSInterfaceBody),
            AstKind::TSPropertySignature(_) => NodeFormSchema::Emit(Node::TSPropertySignature),
            AstKind::TSIndexSignature(_) => NodeFormSchema::Emit(Node::TSIndexSignature),
            AstKind::TSCallSignatureDeclaration(_) => {
                NodeFormSchema::Emit(Node::TSCallSignatureDeclaration)
            }
            AstKind::TSMethodSignature(_) => NodeFormSchema::Emit(Node::TSMethodSignature),
            AstKind::TSConstructSignatureDeclaration(_) => {
                NodeFormSchema::Emit(Node::TSConstructSignatureDeclaration)
            }
            AstKind::TSInterfaceHeritage(_) => NodeFormSchema::Emit(Node::TSInterfaceHeritage),
            AstKind::TSTypePredicate(_) => NodeFormSchema::Emit(Node::TSTypePredicate),
            AstKind::TSModuleDeclaration(_) | AstKind::TSGlobalDeclaration(_) => {
                NodeFormSchema::Emit(Node::TSModuleDeclaration)
            }
            AstKind::TSModuleBlock(_) => NodeFormSchema::Emit(Node::TSModuleBlock),
            AstKind::TSTypeLiteral(_) => NodeFormSchema::Emit(Node::TSTypeLiteral),
            AstKind::TSInferType(_) => NodeFormSchema::Emit(Node::TSInferType),
            AstKind::TSTypeQuery(_) => NodeFormSchema::Emit(Node::TSTypeQuery),
            AstKind::TSImportType(_) => NodeFormSchema::Emit(Node::TSImportType),
            AstKind::TSFunctionType(_) => NodeFormSchema::Emit(Node::TSFunctionType),
            AstKind::TSConstructorType(_) => NodeFormSchema::Emit(Node::TSConstructorType),
            AstKind::TSMappedType(_) => NodeFormSchema::Emit(Node::TSMappedType),
            AstKind::TSTemplateLiteralType(_) => NodeFormSchema::Emit(Node::TSTemplateLiteralType),
            AstKind::TSAsExpression(_) => NodeFormSchema::Emit(Node::TSAsExpression),
            AstKind::TSSatisfiesExpression(_) => NodeFormSchema::Emit(Node::TSSatisfiesExpression),
            AstKind::TSTypeAssertion(_) => NodeFormSchema::Emit(Node::TSTypeAssertion),
            AstKind::TSImportEqualsDeclaration(_) => {
                NodeFormSchema::Emit(Node::TSImportEqualsDeclaration)
            }
            AstKind::TSExternalModuleReference(_) => {
                NodeFormSchema::Emit(Node::TSExternalModuleReference)
            }
            AstKind::TSNonNullExpression(_) => NodeFormSchema::Emit(Node::TSNonNullExpression),
            AstKind::Decorator(_) => NodeFormSchema::Emit(Node::Decorator),
            AstKind::TSExportAssignment(_) => NodeFormSchema::Emit(Node::TSExportAssignment),
            AstKind::TSNamespaceExportDeclaration(_) => {
                NodeFormSchema::Emit(Node::TSNamespaceExportDeclaration)
            }
            AstKind::TSInstantiationExpression(_) => {
                NodeFormSchema::Emit(Node::TSInstantiationExpression)
            }
        }
    };
}

/// Map a native `AstKind` to its `ESTree` `Node` kind or `Transparent`.
pub(super) fn map_node_kind(kind: AstKind<'_>) -> NodeFormSchema {
    map_ast_kind!(kind)
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
