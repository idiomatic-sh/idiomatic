//! Oxc's typed AST mapped to the pinned TypeScript-`ESTree` vocabulary.
//! Parser-only wrappers are transparent; their children retain their standard parent.
use super::constants::{
    COMMONJS_EXTENSION, JSX_EXTENSION, MODULE_EXTENSION, PLAIN_EXTENSION,
    SCRIPT_COMMONJS_EXTENSION, SCRIPT_EXTENSION, SCRIPT_JSX_EXTENSION, SCRIPT_MODULE_EXTENSION,
};
use super::passes::ExpressionEffect;
use super::passes::ExpressionReader;
use super::types::NodeMapping;
use super::types::Production;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Dialect;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use oxc_ast::AstKind;
use oxc_ast::ast::TSAccessibility;
use oxc_ast::ast::{ClassType, FunctionType};
use oxc_ast::ast::{MethodDefinitionKind, PropertyKind};
use oxc_ast_visit::Visit;
use oxc_parser::{Kind as Lexeme, ParseOptions};
use oxc_span::GetSpan as _;
use oxc_span::SourceType;
use ryo_language::connection::errors::WalkError;
/// Exhaustive grammar mapping for Oxc nodes.
macro_rules! map_ast_kind {
    ($kind:expr) => {
        match $kind {
            AstKind::Program(_) => NodeMapping::Emit(Node::Program),
            AstKind::IdentifierName(_)
            | AstKind::IdentifierReference(_)
            | AstKind::BindingIdentifier(_)
            | AstKind::LabelIdentifier(_)
            | AstKind::TSThisParameter(_)
            | AstKind::TSIndexSignatureName(_) => NodeMapping::Emit(Node::Identifier),
            AstKind::ThisExpression(_) => NodeMapping::Emit(Node::ThisExpression),
            AstKind::ArrayExpression(_) => NodeMapping::Emit(Node::ArrayExpression),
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
            | AstKind::JSDocUnknownType(_) => NodeMapping::Transparent,
            AstKind::ObjectExpression(_) => NodeMapping::Emit(Node::ObjectExpression),
            AstKind::ObjectProperty(_)
            | AstKind::AssignmentTargetPropertyIdentifier(_)
            | AstKind::AssignmentTargetPropertyProperty(_)
            | AstKind::BindingProperty(_) => NodeMapping::Emit(Node::Property),
            AstKind::TemplateLiteral(_) => NodeMapping::Emit(Node::TemplateLiteral),
            AstKind::TaggedTemplateExpression(_) => {
                NodeMapping::Emit(Node::TaggedTemplateExpression)
            }
            AstKind::TemplateElement(_) => NodeMapping::Emit(Node::TemplateElement),
            AstKind::ComputedMemberExpression(_)
            | AstKind::StaticMemberExpression(_)
            | AstKind::PrivateFieldExpression(_) => NodeMapping::Emit(Node::MemberExpression),
            AstKind::CallExpression(_) => NodeMapping::Emit(Node::CallExpression),
            AstKind::NewExpression(_) => NodeMapping::Emit(Node::NewExpression),
            AstKind::ImportMeta(_) | AstKind::NewTarget(_) => NodeMapping::Emit(Node::MetaProperty),
            AstKind::SpreadElement(_) => NodeMapping::Emit(Node::SpreadElement),
            AstKind::UpdateExpression(_) => NodeMapping::Emit(Node::UpdateExpression),
            AstKind::UnaryExpression(_) => NodeMapping::Emit(Node::UnaryExpression),
            AstKind::BinaryExpression(_) | AstKind::PrivateInExpression(_) => {
                NodeMapping::Emit(Node::BinaryExpression)
            }
            AstKind::LogicalExpression(_) => NodeMapping::Emit(Node::LogicalExpression),
            AstKind::ConditionalExpression(_) => NodeMapping::Emit(Node::ConditionalExpression),
            AstKind::AssignmentExpression(_) => NodeMapping::Emit(Node::AssignmentExpression),
            AstKind::ArrayAssignmentTarget(_) | AstKind::ArrayPattern(_) => {
                NodeMapping::Emit(Node::ArrayPattern)
            }
            AstKind::ObjectAssignmentTarget(_) | AstKind::ObjectPattern(_) => {
                NodeMapping::Emit(Node::ObjectPattern)
            }
            AstKind::AssignmentTargetRest(_)
            | AstKind::BindingRestElement(_)
            | AstKind::FormalParameterRest(_) => NodeMapping::Emit(Node::RestElement),
            AstKind::AssignmentTargetWithDefault(_) | AstKind::AssignmentPattern(_) => {
                NodeMapping::Emit(Node::AssignmentPattern)
            }
            AstKind::SequenceExpression(_) => NodeMapping::Emit(Node::SequenceExpression),
            AstKind::Super(_) => NodeMapping::Emit(Node::Super),
            AstKind::AwaitExpression(_) => NodeMapping::Emit(Node::AwaitExpression),
            AstKind::ChainExpression(_) => NodeMapping::Emit(Node::ChainExpression),
            AstKind::Directive(_) | AstKind::ExpressionStatement(_) => {
                NodeMapping::Emit(Node::ExpressionStatement)
            }
            AstKind::BlockStatement(_) | AstKind::FunctionBody(_) => {
                NodeMapping::Emit(Node::BlockStatement)
            }
            AstKind::VariableDeclaration(_) => NodeMapping::Emit(Node::VariableDeclaration),
            AstKind::VariableDeclarator(_) => NodeMapping::Emit(Node::VariableDeclarator),
            AstKind::EmptyStatement(_) => NodeMapping::Emit(Node::EmptyStatement),
            AstKind::IfStatement(_) => NodeMapping::Emit(Node::IfStatement),
            AstKind::DoWhileStatement(_) => NodeMapping::Emit(Node::DoWhileStatement),
            AstKind::WhileStatement(_) => NodeMapping::Emit(Node::WhileStatement),
            AstKind::ForStatement(_) => NodeMapping::Emit(Node::ForStatement),
            AstKind::ForInStatement(_) => NodeMapping::Emit(Node::ForInStatement),
            AstKind::ForOfStatement(_) => NodeMapping::Emit(Node::ForOfStatement),
            AstKind::ContinueStatement(_) => NodeMapping::Emit(Node::ContinueStatement),
            AstKind::BreakStatement(_) => NodeMapping::Emit(Node::BreakStatement),
            AstKind::ReturnStatement(_) => NodeMapping::Emit(Node::ReturnStatement),
            AstKind::WithStatement(_) => NodeMapping::Emit(Node::WithStatement),
            AstKind::SwitchStatement(_) => NodeMapping::Emit(Node::SwitchStatement),
            AstKind::SwitchCase(_) => NodeMapping::Emit(Node::SwitchCase),
            AstKind::LabeledStatement(_) => NodeMapping::Emit(Node::LabeledStatement),
            AstKind::ThrowStatement(_) => NodeMapping::Emit(Node::ThrowStatement),
            AstKind::TryStatement(_) => NodeMapping::Emit(Node::TryStatement),
            AstKind::CatchClause(_) => NodeMapping::Emit(Node::CatchClause),
            AstKind::DebuggerStatement(_) => NodeMapping::Emit(Node::DebuggerStatement),
            AstKind::Function(function) => NodeMapping::Emit(match function.r#type {
                FunctionType::FunctionDeclaration => Node::FunctionDeclaration,
                FunctionType::FunctionExpression => Node::FunctionExpression,
                FunctionType::TSDeclareFunction => Node::TSDeclareFunction,
                FunctionType::TSEmptyBodyFunctionExpression => Node::TSEmptyBodyFunctionExpression,
            }),
            AstKind::ArrowFunctionExpression(_) => NodeMapping::Emit(Node::ArrowFunctionExpression),
            AstKind::YieldExpression(_) => NodeMapping::Emit(Node::YieldExpression),
            AstKind::Class(class) => NodeMapping::Emit(match class.r#type {
                ClassType::ClassDeclaration => Node::ClassDeclaration,
                ClassType::ClassExpression => Node::ClassExpression,
            }),
            AstKind::ClassBody(_) => NodeMapping::Emit(Node::ClassBody),
            AstKind::MethodDefinition(_) => NodeMapping::Emit(Node::MethodDefinition),
            AstKind::PropertyDefinition(_) => NodeMapping::Emit(Node::PropertyDefinition),
            AstKind::PrivateIdentifier(_) => NodeMapping::Emit(Node::PrivateIdentifier),
            AstKind::StaticBlock(_) => NodeMapping::Emit(Node::StaticBlock),
            AstKind::AccessorProperty(_) => NodeMapping::Emit(Node::AccessorProperty),
            AstKind::ImportExpression(_) => NodeMapping::Emit(Node::ImportExpression),
            AstKind::ImportDeclaration(_) => NodeMapping::Emit(Node::ImportDeclaration),
            AstKind::ImportSpecifier(_) => NodeMapping::Emit(Node::ImportSpecifier),
            AstKind::ImportDefaultSpecifier(_) => NodeMapping::Emit(Node::ImportDefaultSpecifier),
            AstKind::ImportNamespaceSpecifier(_) => {
                NodeMapping::Emit(Node::ImportNamespaceSpecifier)
            }
            AstKind::ImportAttribute(_) => NodeMapping::Emit(Node::ImportAttribute),
            AstKind::ExportNamedDeclaration(_) => NodeMapping::Emit(Node::ExportNamedDeclaration),
            AstKind::ExportDefaultDeclaration(_) => {
                NodeMapping::Emit(Node::ExportDefaultDeclaration)
            }
            AstKind::ExportAllDeclaration(_) => NodeMapping::Emit(Node::ExportAllDeclaration),
            AstKind::ExportSpecifier(_) => NodeMapping::Emit(Node::ExportSpecifier),
            AstKind::BooleanLiteral(_)
            | AstKind::NullLiteral(_)
            | AstKind::NumericLiteral(_)
            | AstKind::StringLiteral(_)
            | AstKind::BigIntLiteral(_)
            | AstKind::RegExpLiteral(_) => NodeMapping::Emit(Node::Literal),
            AstKind::JSXElement(_) => NodeMapping::Emit(Node::JSXElement),
            AstKind::JSXOpeningElement(_) => NodeMapping::Emit(Node::JSXOpeningElement),
            AstKind::JSXClosingElement(_) => NodeMapping::Emit(Node::JSXClosingElement),
            AstKind::JSXFragment(_) => NodeMapping::Emit(Node::JSXFragment),
            AstKind::JSXOpeningFragment(_) => NodeMapping::Emit(Node::JSXOpeningFragment),
            AstKind::JSXClosingFragment(_) => NodeMapping::Emit(Node::JSXClosingFragment),
            AstKind::JSXNamespacedName(_) => NodeMapping::Emit(Node::JSXNamespacedName),
            AstKind::JSXMemberExpression(_) => NodeMapping::Emit(Node::JSXMemberExpression),
            AstKind::JSXExpressionContainer(_) => NodeMapping::Emit(Node::JSXExpressionContainer),
            AstKind::JSXEmptyExpression(_) => NodeMapping::Emit(Node::JSXEmptyExpression),
            AstKind::JSXAttribute(_) => NodeMapping::Emit(Node::JSXAttribute),
            AstKind::JSXSpreadAttribute(_) => NodeMapping::Emit(Node::JSXSpreadAttribute),
            AstKind::JSXIdentifier(_) => NodeMapping::Emit(Node::JSXIdentifier),
            AstKind::JSXSpreadChild(_) => NodeMapping::Emit(Node::JSXSpreadChild),
            AstKind::JSXText(_) => NodeMapping::Emit(Node::JSXText),
            AstKind::TSEnumDeclaration(_) => NodeMapping::Emit(Node::TSEnumDeclaration),
            AstKind::TSEnumBody(_) => NodeMapping::Emit(Node::TSEnumBody),
            AstKind::TSEnumMember(_) => NodeMapping::Emit(Node::TSEnumMember),
            AstKind::TSTypeAnnotation(_) => NodeMapping::Emit(Node::TSTypeAnnotation),
            AstKind::TSLiteralType(_) => NodeMapping::Emit(Node::TSLiteralType),
            AstKind::TSConditionalType(_) => NodeMapping::Emit(Node::TSConditionalType),
            AstKind::TSUnionType(_) => NodeMapping::Emit(Node::TSUnionType),
            AstKind::TSIntersectionType(_) => NodeMapping::Emit(Node::TSIntersectionType),
            AstKind::TSTypeOperator(_) => NodeMapping::Emit(Node::TSTypeOperator),
            AstKind::TSArrayType(_) => NodeMapping::Emit(Node::TSArrayType),
            AstKind::TSIndexedAccessType(_) => NodeMapping::Emit(Node::TSIndexedAccessType),
            AstKind::TSTupleType(_) => NodeMapping::Emit(Node::TSTupleType),
            AstKind::TSNamedTupleMember(_) => NodeMapping::Emit(Node::TSNamedTupleMember),
            AstKind::TSOptionalType(_) => NodeMapping::Emit(Node::TSOptionalType),
            AstKind::TSRestType(_) => NodeMapping::Emit(Node::TSRestType),
            AstKind::TSAnyKeyword(_) => NodeMapping::Emit(Node::TSAnyKeyword),
            AstKind::TSStringKeyword(_) => NodeMapping::Emit(Node::TSStringKeyword),
            AstKind::TSBooleanKeyword(_) => NodeMapping::Emit(Node::TSBooleanKeyword),
            AstKind::TSNumberKeyword(_) => NodeMapping::Emit(Node::TSNumberKeyword),
            AstKind::TSNeverKeyword(_) => NodeMapping::Emit(Node::TSNeverKeyword),
            AstKind::TSIntrinsicKeyword(_) => NodeMapping::Emit(Node::TSIntrinsicKeyword),
            AstKind::TSUnknownKeyword(_) => NodeMapping::Emit(Node::TSUnknownKeyword),
            AstKind::TSNullKeyword(_) => NodeMapping::Emit(Node::TSNullKeyword),
            AstKind::TSUndefinedKeyword(_) => NodeMapping::Emit(Node::TSUndefinedKeyword),
            AstKind::TSVoidKeyword(_) => NodeMapping::Emit(Node::TSVoidKeyword),
            AstKind::TSSymbolKeyword(_) => NodeMapping::Emit(Node::TSSymbolKeyword),
            AstKind::TSThisType(_) => NodeMapping::Emit(Node::TSThisType),
            AstKind::TSObjectKeyword(_) => NodeMapping::Emit(Node::TSObjectKeyword),
            AstKind::TSBigIntKeyword(_) => NodeMapping::Emit(Node::TSBigIntKeyword),
            AstKind::TSTypeReference(_) => NodeMapping::Emit(Node::TSTypeReference),
            AstKind::TSQualifiedName(_) | AstKind::TSImportTypeQualifiedName(_) => {
                NodeMapping::Emit(Node::TSQualifiedName)
            }
            AstKind::TSTypeParameterInstantiation(_) => {
                NodeMapping::Emit(Node::TSTypeParameterInstantiation)
            }
            AstKind::TSTypeParameter(_) => NodeMapping::Emit(Node::TSTypeParameter),
            AstKind::TSTypeParameterDeclaration(_) => {
                NodeMapping::Emit(Node::TSTypeParameterDeclaration)
            }
            AstKind::TSTypeAliasDeclaration(_) => NodeMapping::Emit(Node::TSTypeAliasDeclaration),
            AstKind::TSClassImplements(_) => NodeMapping::Emit(Node::TSClassImplements),
            AstKind::TSInterfaceDeclaration(_) => NodeMapping::Emit(Node::TSInterfaceDeclaration),
            AstKind::TSInterfaceBody(_) => NodeMapping::Emit(Node::TSInterfaceBody),
            AstKind::TSPropertySignature(_) => NodeMapping::Emit(Node::TSPropertySignature),
            AstKind::TSIndexSignature(_) => NodeMapping::Emit(Node::TSIndexSignature),
            AstKind::TSCallSignatureDeclaration(_) => {
                NodeMapping::Emit(Node::TSCallSignatureDeclaration)
            }
            AstKind::TSMethodSignature(_) => NodeMapping::Emit(Node::TSMethodSignature),
            AstKind::TSConstructSignatureDeclaration(_) => {
                NodeMapping::Emit(Node::TSConstructSignatureDeclaration)
            }
            AstKind::TSInterfaceHeritage(_) => NodeMapping::Emit(Node::TSInterfaceHeritage),
            AstKind::TSTypePredicate(_) => NodeMapping::Emit(Node::TSTypePredicate),
            AstKind::TSModuleDeclaration(_) | AstKind::TSGlobalDeclaration(_) => {
                NodeMapping::Emit(Node::TSModuleDeclaration)
            }
            AstKind::TSModuleBlock(_) => NodeMapping::Emit(Node::TSModuleBlock),
            AstKind::TSTypeLiteral(_) => NodeMapping::Emit(Node::TSTypeLiteral),
            AstKind::TSInferType(_) => NodeMapping::Emit(Node::TSInferType),
            AstKind::TSTypeQuery(_) => NodeMapping::Emit(Node::TSTypeQuery),
            AstKind::TSImportType(_) => NodeMapping::Emit(Node::TSImportType),
            AstKind::TSFunctionType(_) => NodeMapping::Emit(Node::TSFunctionType),
            AstKind::TSConstructorType(_) => NodeMapping::Emit(Node::TSConstructorType),
            AstKind::TSMappedType(_) => NodeMapping::Emit(Node::TSMappedType),
            AstKind::TSTemplateLiteralType(_) => NodeMapping::Emit(Node::TSTemplateLiteralType),
            AstKind::TSAsExpression(_) => NodeMapping::Emit(Node::TSAsExpression),
            AstKind::TSSatisfiesExpression(_) => NodeMapping::Emit(Node::TSSatisfiesExpression),
            AstKind::TSTypeAssertion(_) => NodeMapping::Emit(Node::TSTypeAssertion),
            AstKind::TSImportEqualsDeclaration(_) => {
                NodeMapping::Emit(Node::TSImportEqualsDeclaration)
            }
            AstKind::TSExternalModuleReference(_) => {
                NodeMapping::Emit(Node::TSExternalModuleReference)
            }
            AstKind::TSNonNullExpression(_) => NodeMapping::Emit(Node::TSNonNullExpression),
            AstKind::Decorator(_) => NodeMapping::Emit(Node::Decorator),
            AstKind::TSExportAssignment(_) => NodeMapping::Emit(Node::TSExportAssignment),
            AstKind::TSNamespaceExportDeclaration(_) => {
                NodeMapping::Emit(Node::TSNamespaceExportDeclaration)
            }
            AstKind::TSInstantiationExpression(_) => {
                NodeMapping::Emit(Node::TSInstantiationExpression)
            }
        }
    };
}

/// Native parser production before grammar projection.
struct NodeSchema<'a>(AstKind<'a>);

impl From<NodeSchema<'_>> for NodeMapping {
    fn from(schema: NodeSchema<'_>) -> Self {
        map_ast_kind!(schema.0)
    }
}

/// Resolve a native production before deciding whether to visit its children.
pub(super) fn node_kind(kind: AstKind<'_>) -> NodeMapping {
    NodeSchema(kind).into()
}

/// Accept only known punctuation tokens.
const fn punctuator_token(kind: Lexeme) -> Result<Token, Lexeme> {
    if matches!(
        kind,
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
            | Lexeme::At
    ) {
        Ok(Token::Punctuator)
    } else {
        Err(kind)
    }
}

/// Classify a lexeme by the standard token categories, refusing unknown future parser tokens.
pub(super) fn token_kind(kind: Lexeme) -> Result<Token, Lexeme> {
    if matches!(kind, Lexeme::True | Lexeme::False) {
        return Ok(Token::Boolean);
    }
    if matches!(kind, Lexeme::Null) {
        return Ok(Token::Null);
    }
    if matches!(kind, Lexeme::Let) {
        return Ok(Token::Keyword);
    }
    if matches!(kind, Lexeme::Await) {
        return Ok(Token::Identifier);
    }
    if matches!(kind, Lexeme::Str) {
        return Ok(Token::String);
    }
    if matches!(kind, Lexeme::RegExp) {
        return Ok(Token::RegularExpression);
    }
    if matches!(
        kind,
        Lexeme::NoSubstitutionTemplate
            | Lexeme::TemplateHead
            | Lexeme::TemplateMiddle
            | Lexeme::TemplateTail
    ) {
        return Ok(Token::Template);
    }
    if matches!(kind, Lexeme::PrivateIdentifier) {
        return Ok(Token::PrivateIdentifier);
    }
    if matches!(kind, Lexeme::JSXText) {
        return Ok(Token::JsxText);
    }
    if kind.is_number() {
        return Ok(Token::Numeric);
    }
    if kind.is_reserved_keyword() || kind.is_future_reserved_keyword() {
        return Ok(Token::Keyword);
    }
    if kind.is_identifier_or_keyword() {
        return Ok(Token::Identifier);
    }
    punctuator_token(kind)
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;

/// Omit wrapper parentheses from the numbered grammar.
pub(super) fn parse_options() -> ParseOptions {
    ParseOptions {
        preserve_parens: false,
        ..ParseOptions::default()
    }
}

/// What Oxc reads a file of `dialect` as: what it reads a file of that extension as, a file of declarations as declarations, and
/// every JavaScript file with JSX, as oxlint reads `.js`, `.mjs` and `.cjs` files.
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

impl<'a> Visit<'a> for ExpressionReader<'a> {
    fn enter_node(&mut self, kind: AstKind<'a>) {
        if effect(kind) == ExpressionEffect::Observable {
            self.effect = ExpressionEffect::Observable;
        }
        let name = match node_kind(kind) {
            NodeMapping::Emit(node) => <&'static str>::from(node),
            NodeMapping::Transparent => "wrapper",
        };
        self.shape.push('(');
        self.shape.push_str(name);
        let detail = match (kind, kind.identifier_name()) {
            (AstKind::BinaryExpression(it), _) => it.operator.as_str(),
            (AstKind::LogicalExpression(it), _) => it.operator.as_str(),
            (AstKind::AssignmentExpression(it), _) => it.operator.as_str(),
            (AstKind::UnaryExpression(it), _) => it.operator.as_str(),
            (AstKind::UpdateExpression(it), _) => {
                self.shape.push(if it.prefix { 'p' } else { 's' });
                it.operator.as_str()
            }
            (AstKind::NumericLiteral(it), _) => {
                self.shape.push_str(":number:");
                self.shape.push_str(&it.value.to_bits().to_string());
                return;
            }
            (AstKind::BigIntLiteral(it), _) => {
                self.shape.push_str(":bigint");
                it.value.as_str()
            }
            (AstKind::StringLiteral(it), _) => {
                self.shape.push_str(":string");
                it.value.as_str()
            }
            (AstKind::StaticMemberExpression(it), _) if it.optional => "?.",
            (AstKind::ComputedMemberExpression(it), _) => {
                if it.optional {
                    "?.[]"
                } else {
                    "[]"
                }
            }
            (AstKind::PrivateFieldExpression(it), _) if it.optional => "?.#",
            (AstKind::ObjectProperty(it), _) => {
                self.shape.push(if it.computed { '[' } else { '.' });
                match it.kind {
                    PropertyKind::Init if it.method => "method",
                    PropertyKind::Init => "init",
                    PropertyKind::Get => "get",
                    PropertyKind::Set => "set",
                }
            }
            (AstKind::MethodDefinition(it), _) => {
                self.shape.push(if it.r#static { 's' } else { 'i' });
                self.shape.push(if it.computed { '[' } else { '.' });
                match it.kind {
                    MethodDefinitionKind::Constructor => "constructor",
                    MethodDefinitionKind::Method => "method",
                    MethodDefinitionKind::Get => "get",
                    MethodDefinitionKind::Set => "set",
                }
            }
            (AstKind::PropertyDefinition(it), _) => {
                self.shape.push(if it.r#static { 's' } else { 'i' });
                if it.computed { "[]" } else { "." }
            }
            (AstKind::AccessorProperty(it), _) => {
                self.shape.push(if it.r#static { 's' } else { 'i' });
                if it.computed { "[]" } else { "." }
            }
            (AstKind::ArrowFunctionExpression(it), _) => {
                self.shape.push(if it.r#async { 'a' } else { 's' });
                if it.expression { "expression" } else { "block" }
            }
            (AstKind::YieldExpression(it), _) if it.delegate => "*",
            (AstKind::ImportMeta(_), _) => "import.meta",
            (AstKind::NewTarget(_), _) => "new.target",
            (AstKind::Function(it), _) => match (it.r#async, it.generator) {
                (true, true) => "async*",
                (true, false) => "async",
                (false, true) => "*",
                (false, false) => "",
            },
            (AstKind::CallExpression(it), _) if it.optional => "?.",
            (
                AstKind::BooleanLiteral(_)
                | AstKind::RegExpLiteral(_)
                | AstKind::TemplateElement(_)
                | AstKind::PrivateIdentifier(_)
                | AstKind::JSXText(_)
                | AstKind::JSXIdentifier(_),
                _,
            ) => kind.span().source_text(self.source),
            (_, Some(id)) => id.as_str(),
            (_, None) => "",
        };
        self.shape.push(':');
        self.shape.push_str(&detail.len().to_string());
        self.shape.push(':');
        self.shape.push_str(detail);
    }
    fn leave_node(&mut self, _: AstKind<'a>) {
        self.shape.push(')');
    }
}

/// Expression forms with observable evaluation effects.
fn effect(kind: AstKind<'_>) -> ExpressionEffect {
    if matches!(
        kind,
        AstKind::CallExpression(_)
            | AstKind::NewExpression(_)
            | AstKind::UpdateExpression(_)
            | AstKind::AssignmentExpression(_)
            | AstKind::AwaitExpression(_)
            | AstKind::YieldExpression(_)
            | AstKind::TaggedTemplateExpression(_)
    ) {
        ExpressionEffect::Observable
    } else {
        ExpressionEffect::Pure
    }
}

/// Tag in the registered grammar.
type Tag = u16;
/// The grammar names operator tokens by lexical category.
pub(super) fn tag(kind: Production<'_>) -> Tag {
    let visibility = |access| match access {
        TSAccessibility::Private => Node::TSPrivateKeyword,
        TSAccessibility::Protected => Node::TSProtectedKeyword,
        TSAccessibility::Public => Node::TSPublicKeyword,
    };
    let tag = match kind {
        Production::Native(AstKind::BinaryExpression(it)) if it.operator.is_keyword() => {
            Kind::Token(Token::Keyword)
        }
        Production::Native(AstKind::UnaryExpression(it)) if it.operator.is_keyword() => {
            Kind::Token(Token::Keyword)
        }
        Production::Native(AstKind::VariableDeclaration(it)) if it.declare => {
            Kind::Node(Node::TSDeclareKeyword)
        }
        Production::Native(AstKind::PrivateInExpression(_) | AstKind::VariableDeclaration(_)) => {
            Kind::Token(Token::Keyword)
        }
        Production::Native(
            AstKind::BinaryExpression(_)
            | AstKind::LogicalExpression(_)
            | AstKind::UnaryExpression(_)
            | AstKind::UpdateExpression(_)
            | AstKind::AssignmentExpression(_),
        ) => Kind::Token(Token::Punctuator),
        Production::Native(AstKind::Function(it)) if it.declare => {
            Kind::Node(Node::TSDeclareKeyword)
        }
        Production::Native(AstKind::Function(it)) if it.r#async => Kind::Node(Node::TSAsyncKeyword),
        Production::Native(AstKind::ArrowFunctionExpression(it)) if it.r#async => {
            Kind::Node(Node::TSAsyncKeyword)
        }
        Production::Native(AstKind::Function(it)) if it.generator => Kind::Token(Token::Punctuator),
        Production::Native(AstKind::Class(it)) if it.declare => Kind::Node(Node::TSDeclareKeyword),
        Production::Native(AstKind::Class(it)) if it.r#abstract => {
            Kind::Node(Node::TSAbstractKeyword)
        }
        Production::Native(AstKind::MethodDefinition(it)) if it.r#static => {
            Kind::Node(Node::TSStaticKeyword)
        }
        Production::Native(AstKind::PropertyDefinition(it)) if it.r#static => {
            Kind::Node(Node::TSStaticKeyword)
        }
        Production::Native(AstKind::PropertyDefinition(it)) if it.readonly => {
            Kind::Node(Node::TSReadonlyKeyword)
        }
        Production::Native(AstKind::PropertyDefinition(it)) if it.declare => {
            Kind::Node(Node::TSDeclareKeyword)
        }
        Production::Native(AstKind::MethodDefinition(it)) => {
            return it.accessibility.map_or(0, |value| {
                syntax_types::kind_bits(Kind::Node(visibility(value))).into()
            });
        }
        Production::Native(AstKind::PropertyDefinition(it)) => {
            return it.accessibility.map_or(0, |value| {
                syntax_types::kind_bits(Kind::Node(visibility(value))).into()
            });
        }
        Production::Native(
            AstKind::ExportNamedDeclaration(_)
            | AstKind::ExportAllDeclaration(_)
            | AstKind::ExportDefaultDeclaration(_),
        ) => Kind::Node(Node::TSExportKeyword),
        Production::Synthetic | Production::Native(_) => return 0,
    };
    syntax_types::kind_bits(tag).into()
}
