//! Oxc's typed AST mapped to the pinned TypeScript-`ESTree` vocabulary.
//! Parser-only wrappers are transparent; their children retain their standard parent.
use super::constants::{
    COMMONJS_EXTENSION, JSX_EXTENSION, MODULE_EXTENSION, PLAIN_EXTENSION,
    SCRIPT_COMMONJS_EXTENSION, SCRIPT_EXTENSION, SCRIPT_JSX_EXTENSION, SCRIPT_MODULE_EXTENSION,
};
use super::passes::{ExpressionKeyServicePort, ExpressionReader};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Dialect;
use crate::domain::tokens::types::Token;
use oxc_allocator::Allocator;
use oxc_ast::AstKind;
use oxc_ast::ast::Expression;
use oxc_ast::ast::{ClassType, FunctionType};
use oxc_ast_visit::Visit;
use oxc_parser::Parser;
use oxc_parser::{Kind as Lexeme, ParseOptions};
use oxc_span::GetSpan as _;
use oxc_span::SourceType;
use oxc_syntax::number::{BigintBase, NumberBase};
use ryo_language::{
    SyntaxProperty, author::types::ByteSlice, walk::concepts::syntax_stream::schema::SyntaxValue,
};

/// Exhaustive `AstKind -> Option<Node>` conversion table keeping `From::from` compact.
macro_rules! map_ast_kind {
    ($kind:expr) => {
        match $kind {
            AstKind::Program(_) => Some(Node::Program),
            AstKind::IdentifierName(_)
            | AstKind::IdentifierReference(_)
            | AstKind::BindingIdentifier(_)
            | AstKind::LabelIdentifier(_)
            | AstKind::TSThisParameter(_)
            | AstKind::TSIndexSignatureName(_) => Some(Node::Identifier),
            AstKind::ThisExpression(_) => Some(Node::ThisExpression),
            AstKind::ArrayExpression(_) => Some(Node::ArrayExpression),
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
            | AstKind::JSDocUnknownType(_) => None,
            AstKind::ObjectExpression(_) => Some(Node::ObjectExpression),
            AstKind::ObjectProperty(_)
            | AstKind::AssignmentTargetPropertyIdentifier(_)
            | AstKind::AssignmentTargetPropertyProperty(_)
            | AstKind::BindingProperty(_) => Some(Node::Property),
            AstKind::TemplateLiteral(_) => Some(Node::TemplateLiteral),
            AstKind::TaggedTemplateExpression(_) => Some(Node::TaggedTemplateExpression),
            AstKind::TemplateElement(_) => Some(Node::TemplateElement),
            AstKind::ComputedMemberExpression(_)
            | AstKind::StaticMemberExpression(_)
            | AstKind::PrivateFieldExpression(_) => Some(Node::MemberExpression),
            AstKind::CallExpression(_) => Some(Node::CallExpression),
            AstKind::NewExpression(_) => Some(Node::NewExpression),
            AstKind::ImportMeta(_) | AstKind::NewTarget(_) => Some(Node::MetaProperty),
            AstKind::SpreadElement(_) => Some(Node::SpreadElement),
            AstKind::UpdateExpression(_) => Some(Node::UpdateExpression),
            AstKind::UnaryExpression(_) => Some(Node::UnaryExpression),
            AstKind::BinaryExpression(_) | AstKind::PrivateInExpression(_) => {
                Some(Node::BinaryExpression)
            }
            AstKind::LogicalExpression(_) => Some(Node::LogicalExpression),
            AstKind::ConditionalExpression(_) => Some(Node::ConditionalExpression),
            AstKind::AssignmentExpression(_) => Some(Node::AssignmentExpression),
            AstKind::ArrayAssignmentTarget(_) | AstKind::ArrayPattern(_) => {
                Some(Node::ArrayPattern)
            }
            AstKind::ObjectAssignmentTarget(_) | AstKind::ObjectPattern(_) => {
                Some(Node::ObjectPattern)
            }
            AstKind::AssignmentTargetRest(_)
            | AstKind::BindingRestElement(_)
            | AstKind::FormalParameterRest(_) => Some(Node::RestElement),
            AstKind::AssignmentTargetWithDefault(_) | AstKind::AssignmentPattern(_) => {
                Some(Node::AssignmentPattern)
            }
            AstKind::SequenceExpression(_) => Some(Node::SequenceExpression),
            AstKind::Super(_) => Some(Node::Super),
            AstKind::AwaitExpression(_) => Some(Node::AwaitExpression),
            AstKind::ChainExpression(_) => Some(Node::ChainExpression),
            AstKind::Directive(_) | AstKind::ExpressionStatement(_) => {
                Some(Node::ExpressionStatement)
            }
            AstKind::BlockStatement(_) | AstKind::FunctionBody(_) => Some(Node::BlockStatement),
            AstKind::VariableDeclaration(_) => Some(Node::VariableDeclaration),
            AstKind::VariableDeclarator(_) => Some(Node::VariableDeclarator),
            AstKind::EmptyStatement(_) => Some(Node::EmptyStatement),
            AstKind::IfStatement(_) => Some(Node::IfStatement),
            AstKind::DoWhileStatement(_) => Some(Node::DoWhileStatement),
            AstKind::WhileStatement(_) => Some(Node::WhileStatement),
            AstKind::ForStatement(_) => Some(Node::ForStatement),
            AstKind::ForInStatement(_) => Some(Node::ForInStatement),
            AstKind::ForOfStatement(_) => Some(Node::ForOfStatement),
            AstKind::ContinueStatement(_) => Some(Node::ContinueStatement),
            AstKind::BreakStatement(_) => Some(Node::BreakStatement),
            AstKind::ReturnStatement(_) => Some(Node::ReturnStatement),
            AstKind::WithStatement(_) => Some(Node::WithStatement),
            AstKind::SwitchStatement(_) => Some(Node::SwitchStatement),
            AstKind::SwitchCase(_) => Some(Node::SwitchCase),
            AstKind::LabeledStatement(_) => Some(Node::LabeledStatement),
            AstKind::ThrowStatement(_) => Some(Node::ThrowStatement),
            AstKind::TryStatement(_) => Some(Node::TryStatement),
            AstKind::CatchClause(_) => Some(Node::CatchClause),
            AstKind::DebuggerStatement(_) => Some(Node::DebuggerStatement),
            AstKind::Function(function) => Some(match function.r#type {
                FunctionType::FunctionDeclaration => Node::FunctionDeclaration,
                FunctionType::FunctionExpression => Node::FunctionExpression,
                FunctionType::TSDeclareFunction => Node::TSDeclareFunction,
                FunctionType::TSEmptyBodyFunctionExpression => Node::TSEmptyBodyFunctionExpression,
            }),
            AstKind::ArrowFunctionExpression(_) => Some(Node::ArrowFunctionExpression),
            AstKind::YieldExpression(_) => Some(Node::YieldExpression),
            AstKind::Class(class) => Some(match class.r#type {
                ClassType::ClassDeclaration => Node::ClassDeclaration,
                ClassType::ClassExpression => Node::ClassExpression,
            }),
            AstKind::ClassBody(_) => Some(Node::ClassBody),
            AstKind::MethodDefinition(_) => Some(Node::MethodDefinition),
            AstKind::PropertyDefinition(_) => Some(Node::PropertyDefinition),
            AstKind::PrivateIdentifier(_) => Some(Node::PrivateIdentifier),
            AstKind::StaticBlock(_) => Some(Node::StaticBlock),
            AstKind::AccessorProperty(_) => Some(Node::AccessorProperty),
            AstKind::ImportExpression(_) => Some(Node::ImportExpression),
            AstKind::ImportDeclaration(_) => Some(Node::ImportDeclaration),
            AstKind::ImportSpecifier(_) => Some(Node::ImportSpecifier),
            AstKind::ImportDefaultSpecifier(_) => Some(Node::ImportDefaultSpecifier),
            AstKind::ImportNamespaceSpecifier(_) => Some(Node::ImportNamespaceSpecifier),
            AstKind::ImportAttribute(_) => Some(Node::ImportAttribute),
            AstKind::ExportNamedDeclaration(_) => Some(Node::ExportNamedDeclaration),
            AstKind::ExportDefaultDeclaration(_) => Some(Node::ExportDefaultDeclaration),
            AstKind::ExportAllDeclaration(_) => Some(Node::ExportAllDeclaration),
            AstKind::ExportSpecifier(_) => Some(Node::ExportSpecifier),
            AstKind::BooleanLiteral(_)
            | AstKind::NullLiteral(_)
            | AstKind::NumericLiteral(_)
            | AstKind::StringLiteral(_)
            | AstKind::BigIntLiteral(_)
            | AstKind::RegExpLiteral(_) => Some(Node::Literal),
            AstKind::JSXElement(_) => Some(Node::JSXElement),
            AstKind::JSXOpeningElement(_) => Some(Node::JSXOpeningElement),
            AstKind::JSXClosingElement(_) => Some(Node::JSXClosingElement),
            AstKind::JSXFragment(_) => Some(Node::JSXFragment),
            AstKind::JSXOpeningFragment(_) => Some(Node::JSXOpeningFragment),
            AstKind::JSXClosingFragment(_) => Some(Node::JSXClosingFragment),
            AstKind::JSXNamespacedName(_) => Some(Node::JSXNamespacedName),
            AstKind::JSXMemberExpression(_) => Some(Node::JSXMemberExpression),
            AstKind::JSXExpressionContainer(_) => Some(Node::JSXExpressionContainer),
            AstKind::JSXEmptyExpression(_) => Some(Node::JSXEmptyExpression),
            AstKind::JSXAttribute(_) => Some(Node::JSXAttribute),
            AstKind::JSXSpreadAttribute(_) => Some(Node::JSXSpreadAttribute),
            AstKind::JSXIdentifier(_) => Some(Node::JSXIdentifier),
            AstKind::JSXSpreadChild(_) => Some(Node::JSXSpreadChild),
            AstKind::JSXText(_) => Some(Node::JSXText),
            AstKind::TSEnumDeclaration(_) => Some(Node::TSEnumDeclaration),
            AstKind::TSEnumBody(_) => Some(Node::TSEnumBody),
            AstKind::TSEnumMember(_) => Some(Node::TSEnumMember),
            AstKind::TSTypeAnnotation(_) => Some(Node::TSTypeAnnotation),
            AstKind::TSLiteralType(_) => Some(Node::TSLiteralType),
            AstKind::TSConditionalType(_) => Some(Node::TSConditionalType),
            AstKind::TSUnionType(_) => Some(Node::TSUnionType),
            AstKind::TSIntersectionType(_) => Some(Node::TSIntersectionType),
            AstKind::TSTypeOperator(_) => Some(Node::TSTypeOperator),
            AstKind::TSArrayType(_) => Some(Node::TSArrayType),
            AstKind::TSIndexedAccessType(_) => Some(Node::TSIndexedAccessType),
            AstKind::TSTupleType(_) => Some(Node::TSTupleType),
            AstKind::TSNamedTupleMember(_) => Some(Node::TSNamedTupleMember),
            AstKind::TSOptionalType(_) => Some(Node::TSOptionalType),
            AstKind::TSRestType(_) => Some(Node::TSRestType),
            AstKind::TSAnyKeyword(_) => Some(Node::TSAnyKeyword),
            AstKind::TSStringKeyword(_) => Some(Node::TSStringKeyword),
            AstKind::TSBooleanKeyword(_) => Some(Node::TSBooleanKeyword),
            AstKind::TSNumberKeyword(_) => Some(Node::TSNumberKeyword),
            AstKind::TSNeverKeyword(_) => Some(Node::TSNeverKeyword),
            AstKind::TSIntrinsicKeyword(_) => Some(Node::TSIntrinsicKeyword),
            AstKind::TSUnknownKeyword(_) => Some(Node::TSUnknownKeyword),
            AstKind::TSNullKeyword(_) => Some(Node::TSNullKeyword),
            AstKind::TSUndefinedKeyword(_) => Some(Node::TSUndefinedKeyword),
            AstKind::TSVoidKeyword(_) => Some(Node::TSVoidKeyword),
            AstKind::TSSymbolKeyword(_) => Some(Node::TSSymbolKeyword),
            AstKind::TSThisType(_) => Some(Node::TSThisType),
            AstKind::TSObjectKeyword(_) => Some(Node::TSObjectKeyword),
            AstKind::TSBigIntKeyword(_) => Some(Node::TSBigIntKeyword),
            AstKind::TSTypeReference(_) => Some(Node::TSTypeReference),
            AstKind::TSQualifiedName(_) | AstKind::TSImportTypeQualifiedName(_) => {
                Some(Node::TSQualifiedName)
            }
            AstKind::TSTypeParameterInstantiation(_) => Some(Node::TSTypeParameterInstantiation),
            AstKind::TSTypeParameter(_) => Some(Node::TSTypeParameter),
            AstKind::TSTypeParameterDeclaration(_) => Some(Node::TSTypeParameterDeclaration),
            AstKind::TSTypeAliasDeclaration(_) => Some(Node::TSTypeAliasDeclaration),
            AstKind::TSClassImplements(_) => Some(Node::TSClassImplements),
            AstKind::TSInterfaceDeclaration(_) => Some(Node::TSInterfaceDeclaration),
            AstKind::TSInterfaceBody(_) => Some(Node::TSInterfaceBody),
            AstKind::TSPropertySignature(_) => Some(Node::TSPropertySignature),
            AstKind::TSIndexSignature(_) => Some(Node::TSIndexSignature),
            AstKind::TSCallSignatureDeclaration(_) => Some(Node::TSCallSignatureDeclaration),
            AstKind::TSMethodSignature(_) => Some(Node::TSMethodSignature),
            AstKind::TSConstructSignatureDeclaration(_) => {
                Some(Node::TSConstructSignatureDeclaration)
            }
            AstKind::TSInterfaceHeritage(_) => Some(Node::TSInterfaceHeritage),
            AstKind::TSTypePredicate(_) => Some(Node::TSTypePredicate),
            AstKind::TSModuleDeclaration(_) | AstKind::TSGlobalDeclaration(_) => {
                Some(Node::TSModuleDeclaration)
            }
            AstKind::TSModuleBlock(_) => Some(Node::TSModuleBlock),
            AstKind::TSTypeLiteral(_) => Some(Node::TSTypeLiteral),
            AstKind::TSInferType(_) => Some(Node::TSInferType),
            AstKind::TSTypeQuery(_) => Some(Node::TSTypeQuery),
            AstKind::TSImportType(_) => Some(Node::TSImportType),
            AstKind::TSFunctionType(_) => Some(Node::TSFunctionType),
            AstKind::TSConstructorType(_) => Some(Node::TSConstructorType),
            AstKind::TSMappedType(_) => Some(Node::TSMappedType),
            AstKind::TSTemplateLiteralType(_) => Some(Node::TSTemplateLiteralType),
            AstKind::TSAsExpression(_) => Some(Node::TSAsExpression),
            AstKind::TSSatisfiesExpression(_) => Some(Node::TSSatisfiesExpression),
            AstKind::TSTypeAssertion(_) => Some(Node::TSTypeAssertion),
            AstKind::TSImportEqualsDeclaration(_) => Some(Node::TSImportEqualsDeclaration),
            AstKind::TSExternalModuleReference(_) => Some(Node::TSExternalModuleReference),
            AstKind::TSNonNullExpression(_) => Some(Node::TSNonNullExpression),
            AstKind::Decorator(_) => Some(Node::Decorator),
            AstKind::TSExportAssignment(_) => Some(Node::TSExportAssignment),
            AstKind::TSNamespaceExportDeclaration(_) => Some(Node::TSNamespaceExportDeclaration),
            AstKind::TSInstantiationExpression(_) => Some(Node::TSInstantiationExpression),
        }
    };
}

/// The parser's typed node at the conversion boundary.
struct NodeSchema<'a>(AstKind<'a>);

impl From<NodeSchema<'_>> for Option<Node> {
    fn from(schema: NodeSchema<'_>) -> Self {
        map_ast_kind!(schema.0)
    }
}

/// The standard node for a parser node, or a transparent parser wrapper.
pub(super) fn node_kind(kind: AstKind<'_>) -> Option<Node> {
    NodeSchema(kind).into()
}

/// Returns `Some(Token::Punctuator)` when `kind` is one of the standard ECMAScript/TypeScript punctuator lexemes.
const fn punctuator_token(kind: Lexeme) -> Option<Token> {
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
        Some(Token::Punctuator)
    } else {
        None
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
    punctuator_token(kind).ok_or(kind)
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
pub(super) fn source_type_of(dialect: Dialect) -> SourceType {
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
        .unwrap_or_else(|_| SourceType::ts())
        .with_typescript_definition(declarations);
    if source.is_typescript() {
        source
    } else {
        source.with_jsx(true)
    }
}

/// A spelling is decoded only on a miss in the engine's candidate fact cache.
pub(super) fn fact<'a, Reader>(
    arena: &'a Allocator,
    source: ByteSlice<'a>,
    property: SyntaxProperty,
) -> SyntaxValue
where
    Reader: Visit<'a> + From<&'a str> + ExpressionKeyServicePort,
{
    let Ok(source) = str::from_utf8(source.into()) else {
        return SyntaxValue::Absent;
    };
    let Ok(expression) = Parser::new(arena, source, SourceType::tsx())
        .with_options(parse_options())
        .parse_expression()
    else {
        return SyntaxValue::Absent;
    };
    if expression.span().source_text(source) != source {
        return SyntaxValue::Absent;
    }
    if property == SyntaxProperty::ExpressionKey {
        let mut key = Reader::from(source);
        key.visit_expression(&expression);
        return SyntaxValue::Expression(key.finish());
    }
    let number = |value: i64| SyntaxValue::Number(value.into());
    match (expression, property) {
        (Expression::NumericLiteral(it), SyntaxProperty::NumericRadix) => number(match it.base {
            NumberBase::Decimal | NumberBase::Float => 10,
            NumberBase::Binary => 2,
            NumberBase::Octal => 8,
            NumberBase::Hex => 16,
        }),
        (Expression::NumericLiteral(it), SyntaxProperty::NumericValue) => it
            .value
            .to_string()
            .parse::<i64>()
            .map_or(SyntaxValue::Absent, number),
        (Expression::NumericLiteral(_), SyntaxProperty::NumericWidth) => number(64),
        (Expression::BigIntLiteral(it), SyntaxProperty::NumericRadix) => number(match it.base {
            BigintBase::Decimal => 10,
            BigintBase::Binary => 2,
            BigintBase::Octal => 8,
            BigintBase::Hex => 16,
        }),
        (Expression::BigIntLiteral(it), SyntaxProperty::NumericValue) => {
            it.value.parse::<i64>().map_or(SyntaxValue::Absent, number)
        }
        (Expression::StringLiteral(it), SyntaxProperty::StringDecoded) => {
            SyntaxValue::Text(it.value.to_string())
        }
        (Expression::TemplateLiteral(it), SyntaxProperty::StringDecoded)
            if it.is_no_substitution_template() =>
        {
            it.quasis
                .first()
                .and_then(|it| it.value.cooked)
                .map_or(SyntaxValue::Absent, |value| {
                    SyntaxValue::Text(value.to_string())
                })
        }
        (Expression::StringLiteral(_), SyntaxProperty::StringEscaped) => {
            number(i64::from(source.contains('\\')))
        }
        (Expression::TemplateLiteral(it), SyntaxProperty::StringEscaped)
            if it.is_no_substitution_template() =>
        {
            number(i64::from(source.contains('\\')))
        }
        (_, _) => SyntaxValue::Absent,
    }
}

impl<'a> Visit<'a> for ExpressionReader<'a> {
    fn enter_node(&mut self, kind: AstKind<'a>) {
        let name = node_kind(kind).map_or("wrapper", <&'static str>::from);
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
            (AstKind::ObjectProperty(it), _) if it.computed => "[]",
            (AstKind::ArrowFunctionExpression(it), _) if it.r#async => "async",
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
