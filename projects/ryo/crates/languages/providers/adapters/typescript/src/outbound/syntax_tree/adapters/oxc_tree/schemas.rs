//! Pure Oxc-to-`ESTree` grammar projection and exhaustive lexical classifiers.

use super::constants::{
    COMMONJS_EXTENSION, JSX_EXTENSION, MODULE_EXTENSION, PLAIN_EXTENSION,
    SCRIPT_COMMONJS_EXTENSION, SCRIPT_EXTENSION, SCRIPT_JSX_EXTENSION, SCRIPT_MODULE_EXTENSION,
};
use super::types::{DeferredFacts, LexicalContext, NodeForm, OxcKind, OxcNode, TagBits};
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{
    self as syntax_types, Dialect, DialectResolution, Kind, ScriptPath,
};
use crate::domain::tokens::types::Token;
use oxc_ast::AstKind;
use oxc_ast::ast::{ClassType, Comment, FunctionType, Program, TSAccessibility};
use oxc_parser::ParseOptions;
use oxc_span::{GetSpan as _, SourceType, Span};
use ryo_language::author::types::SourcePath;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeOperator, OperatorTag, SiblingEdges};
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, NameText, Offset};

/// Resolved span and token metadata of a direct operator inside a node.
enum OperatorSpanSchema {
    /// Exact byte span and lexical kind of the direct operator token.
    Present {
        /// Grammar kind bits of the operator token.
        kind: KindBits,
        /// Byte span of the operator token.
        span: ByteSpan,
    },
    /// Operator token was not found in the bounded slice.
    Absent,
}

impl From<OperatorSpanSchema> for NodeOperator {
    fn from(schema: OperatorSpanSchema) -> Self {
        match schema {
            OperatorSpanSchema::Present { kind, span } => Self::Present {
                kind,
                field: FieldCode::from(Field::Operator),
                span,
            },
            OperatorSpanSchema::Absent => Self::Absent,
        }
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
    match DialectResolution::from(ScriptPath(SourcePath::from(<&str>::from(file)))) {
        DialectResolution::Matched(dialect) => Ok(dialect),
        DialectResolution::Unknown => Err(WalkError::Unsupported),
    }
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
    let Ok(base) = SourceType::from_extension(extension) else {
        return Err(WalkError::Unsupported);
    };
    let source = base.with_typescript_definition(declarations);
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
        tag_raw: TagBits(u16::MAX),
        context: LexicalContext::Normal,
        leaf: Flag::Lowered,
        sib_edges: SiblingEdges::Neither,
        facts_state: DeferredFacts::Materialized,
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

/// Outcome of classifying a native Oxc AST node as an exact single-token lexical leaf.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LeafTokenClass {
    /// Node owns exactly one significant token with identical span and known kind.
    Exact(Kind),
    /// Node may own child productions, multiple tokens, or internal trivia.
    General,
}

/// Refine tokens whose `ESTree` lexical kind depends on their syntactic context.
pub(super) const fn lexical_kind(context: LexicalContext, kind: Kind) -> Kind {
    let Kind::Token(token) = kind else {
        return kind;
    };
    let refined = match (context, token) {
        (
            LexicalContext::JsxName,
            Token::Identifier | Token::Keyword | Token::Boolean | Token::Null,
        ) => Token::JsxIdentifier,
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
            | LexicalContext::Identifier
            | LexicalContext::Alias,
            other,
        ) => other,
    };
    Kind::Token(refined)
}

/// Classify identifier-shaped native Oxc leaves into their exact refined lexical token kind.
const fn classify_ident_leaf(context: LexicalContext, kind: AstKind<'_>) -> LeafTokenClass {
    let base = if matches!(
        kind,
        AstKind::IdentifierReference(_) | AstKind::BindingIdentifier(_)
    ) {
        (context, Token::Identifier)
    } else if matches!(
        kind,
        AstKind::IdentifierName(_) | AstKind::LabelIdentifier(_)
    ) {
        let ctx = if matches!(context, LexicalContext::Normal) {
            LexicalContext::Identifier
        } else {
            context
        };
        (ctx, Token::Identifier)
    } else if matches!(kind, AstKind::JSXIdentifier(_)) {
        (LexicalContext::JsxName, Token::Identifier)
    } else if matches!(kind, AstKind::PrivateIdentifier(_)) {
        (context, Token::PrivateIdentifier)
    } else {
        return LeafTokenClass::General;
    };
    LeafTokenClass::Exact(lexical_kind(base.0, Kind::Token(base.1)))
}

/// Classify literal and keyword native Oxc leaves into their exact refined lexical token kind.
const fn classify_literal_leaf(context: LexicalContext, kind: AstKind<'_>) -> LeafTokenClass {
    let token = if matches!(kind, AstKind::StringLiteral(_)) {
        Token::String
    } else if matches!(kind, AstKind::NumericLiteral(_) | AstKind::BigIntLiteral(_)) {
        Token::Numeric
    } else if matches!(kind, AstKind::BooleanLiteral(_)) {
        Token::Boolean
    } else if matches!(kind, AstKind::NullLiteral(_) | AstKind::TSNullKeyword(_)) {
        Token::Null
    } else if matches!(kind, AstKind::RegExpLiteral(_)) {
        Token::RegularExpression
    } else if matches!(kind, AstKind::ThisExpression(_) | AstKind::Super(_)) {
        Token::Keyword
    } else if matches!(kind, AstKind::TemplateElement(_)) {
        Token::Template
    } else if matches!(kind, AstKind::JSXText(_)) {
        Token::JsxText
    } else {
        return LeafTokenClass::General;
    };
    LeafTokenClass::Exact(lexical_kind(context, Kind::Token(token)))
}

/// Single canonical leaf-token classifier shared by both `tokens` enumeration and `token_mask`.
pub(super) const fn classify_native_leaf(
    context: LexicalContext,
    kind: AstKind<'_>,
) -> LeafTokenClass {
    if let LeafTokenClass::Exact(leaf) = classify_ident_leaf(context, kind) {
        return LeafTokenClass::Exact(leaf);
    }
    classify_literal_leaf(context, kind)
}

/// Single-pass scanner state for skipping whitespace, `)`, and comments before an operator.
#[derive(Clone, Copy, PartialEq, Eq)]
enum OpSkipState {
    /// Scanning inter-token trivia or closing parentheses.
    Code,
    /// Skipping a `// ...` line comment until a line terminator.
    LineComment,
    /// Skipping a `/* ... */` block comment until `*/`.
    BlockComment,
}

/// Find the exact byte span of `needle` inside `lo..hi`, skipping whitespace, `)`, and comments.
fn find_operator_span(
    source: &str,
    lo: u32,
    hi: u32,
    needle: &str,
    kind: KindBits,
) -> OperatorSpanSchema {
    let (Ok(start_idx), Ok(end_idx)) = (usize::try_from(lo), usize::try_from(hi)) else {
        return OperatorSpanSchema::Absent;
    };
    if start_idx > end_idx || end_idx > source.len() {
        return OperatorSpanSchema::Absent;
    }
    let mut pos = start_idx;
    let mut state = OpSkipState::Code;
    while pos < end_idx {
        let Some(rest) = source.get(pos..end_idx) else {
            return OperatorSpanSchema::Absent;
        };
        match state {
            OpSkipState::Code => {
                if rest.starts_with("//") {
                    pos += 2;
                    state = OpSkipState::LineComment;
                } else if rest.starts_with("/*") {
                    pos += 2;
                    state = OpSkipState::BlockComment;
                } else if let Some(ch) = rest.chars().next()
                    && (ch.is_whitespace() || ch == ')')
                {
                    pos += ch.len_utf8();
                } else {
                    break;
                }
            }
            OpSkipState::LineComment => {
                let Some(ch) = rest.chars().next() else {
                    break;
                };
                pos += ch.len_utf8();
                if matches!(ch, '\n' | '\r' | '\u{2028}' | '\u{2029}') {
                    state = OpSkipState::Code;
                }
            }
            OpSkipState::BlockComment => {
                if rest.starts_with("*/") {
                    pos += 2;
                    state = OpSkipState::Code;
                } else if let Some(ch) = rest.chars().next() {
                    pos += ch.len_utf8();
                } else {
                    break;
                }
            }
        }
    }
    if state != OpSkipState::Code {
        return OperatorSpanSchema::Absent;
    }
    let Some(rest) = source.get(pos..end_idx) else {
        return OperatorSpanSchema::Absent;
    };
    if rest.starts_with(needle) {
        let (Ok(op_start), Ok(op_end)) = (u32::try_from(pos), u32::try_from(pos + needle.len()))
        else {
            return OperatorSpanSchema::Absent;
        };
        OperatorSpanSchema::Present {
            kind,
            span: ByteSpan {
                start: op_start.into(),
                end: op_end.into(),
            },
        }
    } else {
        OperatorSpanSchema::Absent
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
    NodeOperator::from(find_operator_span(
        source,
        lo,
        hi,
        needle,
        syntax_types::kind_bits(Kind::Token(token)),
    ))
}

/// Closed operator/modifier tag for declaration and class-member nodes.
#[inline]
fn declaration_operator_tag(native: AstKind<'_>) -> OperatorTag {
    let vis = |access| match access {
        TSAccessibility::Private => Node::TSPrivateKeyword,
        TSAccessibility::Protected => Node::TSProtectedKeyword,
        TSAccessibility::Public => Node::TSPublicKeyword,
    };
    let tag = |entry: Kind| OperatorTag::Kind(syntax_types::kind_bits(entry));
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

/// Closed operator/modifier tag for a node handle (zero raw `u16` sentinel).
#[inline]
pub(super) fn operator_tag(node: Node, kind: OxcKind<'_>) -> OperatorTag {
    if !matches!(
        node,
        Node::BinaryExpression
            | Node::UnaryExpression
            | Node::VariableDeclaration
            | Node::LogicalExpression
            | Node::UpdateExpression
            | Node::AssignmentExpression
            | Node::FunctionDeclaration
            | Node::FunctionExpression
            | Node::ArrowFunctionExpression
            | Node::ClassDeclaration
            | Node::ClassExpression
            | Node::MethodDefinition
            | Node::PropertyDefinition
            | Node::ExportNamedDeclaration
            | Node::ExportAllDeclaration
            | Node::ExportDefaultDeclaration
    ) {
        return OperatorTag::Absent;
    }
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
    declaration_operator_tag(native)
}

/// Exhaustive Oxc-to-`ESTree` kind mapping across all 189 `AstKind` variants (zero wildcards).
macro_rules! map_ast_kind {
    ($kind:expr) => {
        match $kind {
            AstKind::Program(_) => NodeForm::Emit(Node::Program),
            AstKind::IdentifierName(_)
            | AstKind::IdentifierReference(_)
            | AstKind::BindingIdentifier(_)
            | AstKind::LabelIdentifier(_)
            | AstKind::TSThisParameter(_)
            | AstKind::TSIndexSignatureName(_) => NodeForm::Emit(Node::Identifier),
            AstKind::ThisExpression(_) => NodeForm::Emit(Node::ThisExpression),
            AstKind::ArrayExpression(_) => NodeForm::Emit(Node::ArrayExpression),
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
            | AstKind::JSDocUnknownType(_) => NodeForm::Transparent,
            AstKind::ObjectExpression(_) => NodeForm::Emit(Node::ObjectExpression),
            AstKind::ObjectProperty(_)
            | AstKind::AssignmentTargetPropertyIdentifier(_)
            | AstKind::AssignmentTargetPropertyProperty(_)
            | AstKind::BindingProperty(_) => NodeForm::Emit(Node::Property),
            AstKind::TemplateLiteral(_) => NodeForm::Emit(Node::TemplateLiteral),
            AstKind::TaggedTemplateExpression(_) => NodeForm::Emit(Node::TaggedTemplateExpression),
            AstKind::TemplateElement(_) => NodeForm::Emit(Node::TemplateElement),
            AstKind::ComputedMemberExpression(_)
            | AstKind::StaticMemberExpression(_)
            | AstKind::PrivateFieldExpression(_) => NodeForm::Emit(Node::MemberExpression),
            AstKind::CallExpression(_) => NodeForm::Emit(Node::CallExpression),
            AstKind::NewExpression(_) => NodeForm::Emit(Node::NewExpression),
            AstKind::ImportMeta(_) | AstKind::NewTarget(_) => NodeForm::Emit(Node::MetaProperty),
            AstKind::SpreadElement(_) => NodeForm::Emit(Node::SpreadElement),
            AstKind::UpdateExpression(_) => NodeForm::Emit(Node::UpdateExpression),
            AstKind::UnaryExpression(_) => NodeForm::Emit(Node::UnaryExpression),
            AstKind::BinaryExpression(_) | AstKind::PrivateInExpression(_) => {
                NodeForm::Emit(Node::BinaryExpression)
            }
            AstKind::LogicalExpression(_) => NodeForm::Emit(Node::LogicalExpression),
            AstKind::ConditionalExpression(_) => NodeForm::Emit(Node::ConditionalExpression),
            AstKind::AssignmentExpression(_) => NodeForm::Emit(Node::AssignmentExpression),
            AstKind::ArrayAssignmentTarget(_) | AstKind::ArrayPattern(_) => {
                NodeForm::Emit(Node::ArrayPattern)
            }
            AstKind::ObjectAssignmentTarget(_) | AstKind::ObjectPattern(_) => {
                NodeForm::Emit(Node::ObjectPattern)
            }
            AstKind::AssignmentTargetRest(_)
            | AstKind::BindingRestElement(_)
            | AstKind::FormalParameterRest(_) => NodeForm::Emit(Node::RestElement),
            AstKind::AssignmentTargetWithDefault(_) | AstKind::AssignmentPattern(_) => {
                NodeForm::Emit(Node::AssignmentPattern)
            }
            AstKind::SequenceExpression(_) => NodeForm::Emit(Node::SequenceExpression),
            AstKind::Super(_) => NodeForm::Emit(Node::Super),
            AstKind::AwaitExpression(_) => NodeForm::Emit(Node::AwaitExpression),
            AstKind::ChainExpression(_) => NodeForm::Emit(Node::ChainExpression),
            AstKind::Directive(_) | AstKind::ExpressionStatement(_) => {
                NodeForm::Emit(Node::ExpressionStatement)
            }
            AstKind::BlockStatement(_) | AstKind::FunctionBody(_) => {
                NodeForm::Emit(Node::BlockStatement)
            }
            AstKind::VariableDeclaration(_) => NodeForm::Emit(Node::VariableDeclaration),
            AstKind::VariableDeclarator(_) => NodeForm::Emit(Node::VariableDeclarator),
            AstKind::EmptyStatement(_) => NodeForm::Emit(Node::EmptyStatement),
            AstKind::IfStatement(_) => NodeForm::Emit(Node::IfStatement),
            AstKind::DoWhileStatement(_) => NodeForm::Emit(Node::DoWhileStatement),
            AstKind::WhileStatement(_) => NodeForm::Emit(Node::WhileStatement),
            AstKind::ForStatement(_) => NodeForm::Emit(Node::ForStatement),
            AstKind::ForInStatement(_) => NodeForm::Emit(Node::ForInStatement),
            AstKind::ForOfStatement(_) => NodeForm::Emit(Node::ForOfStatement),
            AstKind::ContinueStatement(_) => NodeForm::Emit(Node::ContinueStatement),
            AstKind::BreakStatement(_) => NodeForm::Emit(Node::BreakStatement),
            AstKind::ReturnStatement(_) => NodeForm::Emit(Node::ReturnStatement),
            AstKind::WithStatement(_) => NodeForm::Emit(Node::WithStatement),
            AstKind::SwitchStatement(_) => NodeForm::Emit(Node::SwitchStatement),
            AstKind::SwitchCase(_) => NodeForm::Emit(Node::SwitchCase),
            AstKind::LabeledStatement(_) => NodeForm::Emit(Node::LabeledStatement),
            AstKind::ThrowStatement(_) => NodeForm::Emit(Node::ThrowStatement),
            AstKind::TryStatement(_) => NodeForm::Emit(Node::TryStatement),
            AstKind::CatchClause(_) => NodeForm::Emit(Node::CatchClause),
            AstKind::DebuggerStatement(_) => NodeForm::Emit(Node::DebuggerStatement),
            AstKind::Function(func) => NodeForm::Emit(match func.r#type {
                FunctionType::FunctionDeclaration => Node::FunctionDeclaration,
                FunctionType::FunctionExpression => Node::FunctionExpression,
                FunctionType::TSDeclareFunction => Node::TSDeclareFunction,
                FunctionType::TSEmptyBodyFunctionExpression => Node::TSEmptyBodyFunctionExpression,
            }),
            AstKind::ArrowFunctionExpression(_) => NodeForm::Emit(Node::ArrowFunctionExpression),
            AstKind::YieldExpression(_) => NodeForm::Emit(Node::YieldExpression),
            AstKind::Class(class) => NodeForm::Emit(match class.r#type {
                ClassType::ClassDeclaration => Node::ClassDeclaration,
                ClassType::ClassExpression => Node::ClassExpression,
            }),
            AstKind::ClassBody(_) => NodeForm::Emit(Node::ClassBody),
            AstKind::MethodDefinition(_) => NodeForm::Emit(Node::MethodDefinition),
            AstKind::PropertyDefinition(_) => NodeForm::Emit(Node::PropertyDefinition),
            AstKind::PrivateIdentifier(_) => NodeForm::Emit(Node::PrivateIdentifier),
            AstKind::StaticBlock(_) => NodeForm::Emit(Node::StaticBlock),
            AstKind::AccessorProperty(_) => NodeForm::Emit(Node::AccessorProperty),
            AstKind::ImportExpression(_) => NodeForm::Emit(Node::ImportExpression),
            AstKind::ImportDeclaration(_) => NodeForm::Emit(Node::ImportDeclaration),
            AstKind::ImportSpecifier(_) => NodeForm::Emit(Node::ImportSpecifier),
            AstKind::ImportDefaultSpecifier(_) => NodeForm::Emit(Node::ImportDefaultSpecifier),
            AstKind::ImportNamespaceSpecifier(_) => NodeForm::Emit(Node::ImportNamespaceSpecifier),
            AstKind::ImportAttribute(_) => NodeForm::Emit(Node::ImportAttribute),
            AstKind::ExportNamedDeclaration(_) => NodeForm::Emit(Node::ExportNamedDeclaration),
            AstKind::ExportDefaultDeclaration(_) => NodeForm::Emit(Node::ExportDefaultDeclaration),
            AstKind::ExportAllDeclaration(_) => NodeForm::Emit(Node::ExportAllDeclaration),
            AstKind::ExportSpecifier(_) => NodeForm::Emit(Node::ExportSpecifier),
            AstKind::BooleanLiteral(_)
            | AstKind::NullLiteral(_)
            | AstKind::NumericLiteral(_)
            | AstKind::StringLiteral(_)
            | AstKind::BigIntLiteral(_)
            | AstKind::RegExpLiteral(_) => NodeForm::Emit(Node::Literal),
            AstKind::JSXElement(_) => NodeForm::Emit(Node::JSXElement),
            AstKind::JSXOpeningElement(_) => NodeForm::Emit(Node::JSXOpeningElement),
            AstKind::JSXClosingElement(_) => NodeForm::Emit(Node::JSXClosingElement),
            AstKind::JSXFragment(_) => NodeForm::Emit(Node::JSXFragment),
            AstKind::JSXOpeningFragment(_) => NodeForm::Emit(Node::JSXOpeningFragment),
            AstKind::JSXClosingFragment(_) => NodeForm::Emit(Node::JSXClosingFragment),
            AstKind::JSXNamespacedName(_) => NodeForm::Emit(Node::JSXNamespacedName),
            AstKind::JSXMemberExpression(_) => NodeForm::Emit(Node::JSXMemberExpression),
            AstKind::JSXExpressionContainer(_) => NodeForm::Emit(Node::JSXExpressionContainer),
            AstKind::JSXEmptyExpression(_) => NodeForm::Emit(Node::JSXEmptyExpression),
            AstKind::JSXAttribute(_) => NodeForm::Emit(Node::JSXAttribute),
            AstKind::JSXSpreadAttribute(_) => NodeForm::Emit(Node::JSXSpreadAttribute),
            AstKind::JSXIdentifier(_) => NodeForm::Emit(Node::JSXIdentifier),
            AstKind::JSXSpreadChild(_) => NodeForm::Emit(Node::JSXSpreadChild),
            AstKind::JSXText(_) => NodeForm::Emit(Node::JSXText),
            AstKind::TSEnumDeclaration(_) => NodeForm::Emit(Node::TSEnumDeclaration),
            AstKind::TSEnumBody(_) => NodeForm::Emit(Node::TSEnumBody),
            AstKind::TSEnumMember(_) => NodeForm::Emit(Node::TSEnumMember),
            AstKind::TSTypeAnnotation(_) => NodeForm::Emit(Node::TSTypeAnnotation),
            AstKind::TSLiteralType(_) => NodeForm::Emit(Node::TSLiteralType),
            AstKind::TSConditionalType(_) => NodeForm::Emit(Node::TSConditionalType),
            AstKind::TSUnionType(_) => NodeForm::Emit(Node::TSUnionType),
            AstKind::TSIntersectionType(_) => NodeForm::Emit(Node::TSIntersectionType),
            AstKind::TSTypeOperator(_) => NodeForm::Emit(Node::TSTypeOperator),
            AstKind::TSArrayType(_) => NodeForm::Emit(Node::TSArrayType),
            AstKind::TSIndexedAccessType(_) => NodeForm::Emit(Node::TSIndexedAccessType),
            AstKind::TSTupleType(_) => NodeForm::Emit(Node::TSTupleType),
            AstKind::TSNamedTupleMember(_) => NodeForm::Emit(Node::TSNamedTupleMember),
            AstKind::TSOptionalType(_) => NodeForm::Emit(Node::TSOptionalType),
            AstKind::TSRestType(_) => NodeForm::Emit(Node::TSRestType),
            AstKind::TSAnyKeyword(_) => NodeForm::Emit(Node::TSAnyKeyword),
            AstKind::TSStringKeyword(_) => NodeForm::Emit(Node::TSStringKeyword),
            AstKind::TSBooleanKeyword(_) => NodeForm::Emit(Node::TSBooleanKeyword),
            AstKind::TSNumberKeyword(_) => NodeForm::Emit(Node::TSNumberKeyword),
            AstKind::TSNeverKeyword(_) => NodeForm::Emit(Node::TSNeverKeyword),
            AstKind::TSIntrinsicKeyword(_) => NodeForm::Emit(Node::TSIntrinsicKeyword),
            AstKind::TSUnknownKeyword(_) => NodeForm::Emit(Node::TSUnknownKeyword),
            AstKind::TSNullKeyword(_) => NodeForm::Emit(Node::TSNullKeyword),
            AstKind::TSUndefinedKeyword(_) => NodeForm::Emit(Node::TSUndefinedKeyword),
            AstKind::TSVoidKeyword(_) => NodeForm::Emit(Node::TSVoidKeyword),
            AstKind::TSSymbolKeyword(_) => NodeForm::Emit(Node::TSSymbolKeyword),
            AstKind::TSThisType(_) => NodeForm::Emit(Node::TSThisType),
            AstKind::TSObjectKeyword(_) => NodeForm::Emit(Node::TSObjectKeyword),
            AstKind::TSBigIntKeyword(_) => NodeForm::Emit(Node::TSBigIntKeyword),
            AstKind::TSTypeReference(_) => NodeForm::Emit(Node::TSTypeReference),
            AstKind::TSQualifiedName(_) | AstKind::TSImportTypeQualifiedName(_) => {
                NodeForm::Emit(Node::TSQualifiedName)
            }
            AstKind::TSTypeParameterInstantiation(_) => {
                NodeForm::Emit(Node::TSTypeParameterInstantiation)
            }
            AstKind::TSTypeParameter(_) => NodeForm::Emit(Node::TSTypeParameter),
            AstKind::TSTypeParameterDeclaration(_) => {
                NodeForm::Emit(Node::TSTypeParameterDeclaration)
            }
            AstKind::TSTypeAliasDeclaration(_) => NodeForm::Emit(Node::TSTypeAliasDeclaration),
            AstKind::TSClassImplements(_) => NodeForm::Emit(Node::TSClassImplements),
            AstKind::TSInterfaceDeclaration(_) => NodeForm::Emit(Node::TSInterfaceDeclaration),
            AstKind::TSInterfaceBody(_) => NodeForm::Emit(Node::TSInterfaceBody),
            AstKind::TSPropertySignature(_) => NodeForm::Emit(Node::TSPropertySignature),
            AstKind::TSIndexSignature(_) => NodeForm::Emit(Node::TSIndexSignature),
            AstKind::TSCallSignatureDeclaration(_) => {
                NodeForm::Emit(Node::TSCallSignatureDeclaration)
            }
            AstKind::TSMethodSignature(_) => NodeForm::Emit(Node::TSMethodSignature),
            AstKind::TSConstructSignatureDeclaration(_) => {
                NodeForm::Emit(Node::TSConstructSignatureDeclaration)
            }
            AstKind::TSInterfaceHeritage(_) => NodeForm::Emit(Node::TSInterfaceHeritage),
            AstKind::TSTypePredicate(_) => NodeForm::Emit(Node::TSTypePredicate),
            AstKind::TSModuleDeclaration(_) | AstKind::TSGlobalDeclaration(_) => {
                NodeForm::Emit(Node::TSModuleDeclaration)
            }
            AstKind::TSModuleBlock(_) => NodeForm::Emit(Node::TSModuleBlock),
            AstKind::TSTypeLiteral(_) => NodeForm::Emit(Node::TSTypeLiteral),
            AstKind::TSInferType(_) => NodeForm::Emit(Node::TSInferType),
            AstKind::TSTypeQuery(_) => NodeForm::Emit(Node::TSTypeQuery),
            AstKind::TSImportType(_) => NodeForm::Emit(Node::TSImportType),
            AstKind::TSFunctionType(_) => NodeForm::Emit(Node::TSFunctionType),
            AstKind::TSConstructorType(_) => NodeForm::Emit(Node::TSConstructorType),
            AstKind::TSMappedType(_) => NodeForm::Emit(Node::TSMappedType),
            AstKind::TSTemplateLiteralType(_) => NodeForm::Emit(Node::TSTemplateLiteralType),
            AstKind::TSAsExpression(_) => NodeForm::Emit(Node::TSAsExpression),
            AstKind::TSSatisfiesExpression(_) => NodeForm::Emit(Node::TSSatisfiesExpression),
            AstKind::TSTypeAssertion(_) => NodeForm::Emit(Node::TSTypeAssertion),
            AstKind::TSImportEqualsDeclaration(_) => {
                NodeForm::Emit(Node::TSImportEqualsDeclaration)
            }
            AstKind::TSExternalModuleReference(_) => {
                NodeForm::Emit(Node::TSExternalModuleReference)
            }
            AstKind::TSNonNullExpression(_) => NodeForm::Emit(Node::TSNonNullExpression),
            AstKind::Decorator(_) => NodeForm::Emit(Node::Decorator),
            AstKind::TSExportAssignment(_) => NodeForm::Emit(Node::TSExportAssignment),
            AstKind::TSNamespaceExportDeclaration(_) => {
                NodeForm::Emit(Node::TSNamespaceExportDeclaration)
            }
            AstKind::TSInstantiationExpression(_) => {
                NodeForm::Emit(Node::TSInstantiationExpression)
            }
        }
    };
}

/// Map a native `AstKind` to its `ESTree` `Node` kind or `Transparent`.
#[inline]
pub(super) fn map_node_kind(kind: AstKind<'_>) -> NodeForm {
    map_ast_kind!(kind)
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
