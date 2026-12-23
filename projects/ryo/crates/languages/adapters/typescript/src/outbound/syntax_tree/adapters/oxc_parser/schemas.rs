//! Oxc's typed AST mapped to the pinned TypeScript-`ESTree` vocabulary.
//! Parser-only wrappers are transparent; their children retain their standard parent.
use super::types::{GrammarMapping, ScriptEffect};
use crate::domain::nodes::types::Node;

use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use oxc_ast::AstKind;
use oxc_ast::ast::TSAccessibility;
use oxc_ast::ast::{ClassType, FunctionType};
use oxc_ast::ast::{MethodDefinitionKind, PropertyKind};

use oxc_parser::Kind as Lexeme;
use oxc_span::{GetSpan as _, SourceType};
use oxc_syntax::operator::UnaryOperator;
use ryo_language::{NameText, connection::errors::WalkError};

/// Exhaustive grammar mapping for Oxc nodes.
macro_rules! map_ast_kind {
    ($kind:expr) => {
        match $kind {
            AstKind::Program(_) => GrammarMapping::Emit(Node::Program),
            AstKind::IdentifierName(_)
            | AstKind::IdentifierReference(_)
            | AstKind::BindingIdentifier(_)
            | AstKind::LabelIdentifier(_)
            | AstKind::TSThisParameter(_)
            | AstKind::TSIndexSignatureName(_) => GrammarMapping::Emit(Node::Identifier),
            AstKind::ThisExpression(_) => GrammarMapping::Emit(Node::ThisExpression),
            AstKind::ArrayExpression(_) => GrammarMapping::Emit(Node::ArrayExpression),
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
            | AstKind::JSDocUnknownType(_) => GrammarMapping::Transparent,
            AstKind::ObjectExpression(_) => GrammarMapping::Emit(Node::ObjectExpression),
            AstKind::ObjectProperty(_)
            | AstKind::AssignmentTargetPropertyIdentifier(_)
            | AstKind::AssignmentTargetPropertyProperty(_)
            | AstKind::BindingProperty(_) => GrammarMapping::Emit(Node::Property),
            AstKind::TemplateLiteral(_) => GrammarMapping::Emit(Node::TemplateLiteral),
            AstKind::TaggedTemplateExpression(_) => {
                GrammarMapping::Emit(Node::TaggedTemplateExpression)
            }
            AstKind::TemplateElement(_) => GrammarMapping::Emit(Node::TemplateElement),
            AstKind::ComputedMemberExpression(_)
            | AstKind::StaticMemberExpression(_)
            | AstKind::PrivateFieldExpression(_) => GrammarMapping::Emit(Node::MemberExpression),
            AstKind::CallExpression(_) => GrammarMapping::Emit(Node::CallExpression),
            AstKind::NewExpression(_) => GrammarMapping::Emit(Node::NewExpression),
            AstKind::ImportMeta(_) | AstKind::NewTarget(_) => {
                GrammarMapping::Emit(Node::MetaProperty)
            }
            AstKind::SpreadElement(_) => GrammarMapping::Emit(Node::SpreadElement),
            AstKind::UpdateExpression(_) => GrammarMapping::Emit(Node::UpdateExpression),
            AstKind::UnaryExpression(_) => GrammarMapping::Emit(Node::UnaryExpression),
            AstKind::BinaryExpression(_) | AstKind::PrivateInExpression(_) => {
                GrammarMapping::Emit(Node::BinaryExpression)
            }
            AstKind::LogicalExpression(_) => GrammarMapping::Emit(Node::LogicalExpression),
            AstKind::ConditionalExpression(_) => GrammarMapping::Emit(Node::ConditionalExpression),
            AstKind::AssignmentExpression(_) => GrammarMapping::Emit(Node::AssignmentExpression),
            AstKind::ArrayAssignmentTarget(_) | AstKind::ArrayPattern(_) => {
                GrammarMapping::Emit(Node::ArrayPattern)
            }
            AstKind::ObjectAssignmentTarget(_) | AstKind::ObjectPattern(_) => {
                GrammarMapping::Emit(Node::ObjectPattern)
            }
            AstKind::AssignmentTargetRest(_)
            | AstKind::BindingRestElement(_)
            | AstKind::FormalParameterRest(_) => GrammarMapping::Emit(Node::RestElement),
            AstKind::AssignmentTargetWithDefault(_) | AstKind::AssignmentPattern(_) => {
                GrammarMapping::Emit(Node::AssignmentPattern)
            }
            AstKind::SequenceExpression(_) => GrammarMapping::Emit(Node::SequenceExpression),
            AstKind::Super(_) => GrammarMapping::Emit(Node::Super),
            AstKind::AwaitExpression(_) => GrammarMapping::Emit(Node::AwaitExpression),
            AstKind::ChainExpression(_) => GrammarMapping::Emit(Node::ChainExpression),
            AstKind::Directive(_) | AstKind::ExpressionStatement(_) => {
                GrammarMapping::Emit(Node::ExpressionStatement)
            }
            AstKind::BlockStatement(_) | AstKind::FunctionBody(_) => {
                GrammarMapping::Emit(Node::BlockStatement)
            }
            AstKind::VariableDeclaration(_) => GrammarMapping::Emit(Node::VariableDeclaration),
            AstKind::VariableDeclarator(_) => GrammarMapping::Emit(Node::VariableDeclarator),
            AstKind::EmptyStatement(_) => GrammarMapping::Emit(Node::EmptyStatement),
            AstKind::IfStatement(_) => GrammarMapping::Emit(Node::IfStatement),
            AstKind::DoWhileStatement(_) => GrammarMapping::Emit(Node::DoWhileStatement),
            AstKind::WhileStatement(_) => GrammarMapping::Emit(Node::WhileStatement),
            AstKind::ForStatement(_) => GrammarMapping::Emit(Node::ForStatement),
            AstKind::ForInStatement(_) => GrammarMapping::Emit(Node::ForInStatement),
            AstKind::ForOfStatement(_) => GrammarMapping::Emit(Node::ForOfStatement),
            AstKind::ContinueStatement(_) => GrammarMapping::Emit(Node::ContinueStatement),
            AstKind::BreakStatement(_) => GrammarMapping::Emit(Node::BreakStatement),
            AstKind::ReturnStatement(_) => GrammarMapping::Emit(Node::ReturnStatement),
            AstKind::WithStatement(_) => GrammarMapping::Emit(Node::WithStatement),
            AstKind::SwitchStatement(_) => GrammarMapping::Emit(Node::SwitchStatement),
            AstKind::SwitchCase(_) => GrammarMapping::Emit(Node::SwitchCase),
            AstKind::LabeledStatement(_) => GrammarMapping::Emit(Node::LabeledStatement),
            AstKind::ThrowStatement(_) => GrammarMapping::Emit(Node::ThrowStatement),
            AstKind::TryStatement(_) => GrammarMapping::Emit(Node::TryStatement),
            AstKind::CatchClause(_) => GrammarMapping::Emit(Node::CatchClause),
            AstKind::DebuggerStatement(_) => GrammarMapping::Emit(Node::DebuggerStatement),
            AstKind::Function(function) => GrammarMapping::Emit(match function.r#type {
                FunctionType::FunctionDeclaration => Node::FunctionDeclaration,
                FunctionType::FunctionExpression => Node::FunctionExpression,
                FunctionType::TSDeclareFunction => Node::TSDeclareFunction,
                FunctionType::TSEmptyBodyFunctionExpression => Node::TSEmptyBodyFunctionExpression,
            }),
            AstKind::ArrowFunctionExpression(_) => {
                GrammarMapping::Emit(Node::ArrowFunctionExpression)
            }
            AstKind::YieldExpression(_) => GrammarMapping::Emit(Node::YieldExpression),
            AstKind::Class(class) => GrammarMapping::Emit(match class.r#type {
                ClassType::ClassDeclaration => Node::ClassDeclaration,
                ClassType::ClassExpression => Node::ClassExpression,
            }),
            AstKind::ClassBody(_) => GrammarMapping::Emit(Node::ClassBody),
            AstKind::MethodDefinition(_) => GrammarMapping::Emit(Node::MethodDefinition),
            AstKind::PropertyDefinition(_) => GrammarMapping::Emit(Node::PropertyDefinition),
            AstKind::PrivateIdentifier(_) => GrammarMapping::Emit(Node::PrivateIdentifier),
            AstKind::StaticBlock(_) => GrammarMapping::Emit(Node::StaticBlock),
            AstKind::AccessorProperty(_) => GrammarMapping::Emit(Node::AccessorProperty),
            AstKind::ImportExpression(_) => GrammarMapping::Emit(Node::ImportExpression),
            AstKind::ImportDeclaration(_) => GrammarMapping::Emit(Node::ImportDeclaration),
            AstKind::ImportSpecifier(_) => GrammarMapping::Emit(Node::ImportSpecifier),
            AstKind::ImportDefaultSpecifier(_) => {
                GrammarMapping::Emit(Node::ImportDefaultSpecifier)
            }
            AstKind::ImportNamespaceSpecifier(_) => {
                GrammarMapping::Emit(Node::ImportNamespaceSpecifier)
            }
            AstKind::ImportAttribute(_) => GrammarMapping::Emit(Node::ImportAttribute),
            AstKind::ExportNamedDeclaration(_) => {
                GrammarMapping::Emit(Node::ExportNamedDeclaration)
            }
            AstKind::ExportDefaultDeclaration(_) => {
                GrammarMapping::Emit(Node::ExportDefaultDeclaration)
            }
            AstKind::ExportAllDeclaration(_) => GrammarMapping::Emit(Node::ExportAllDeclaration),
            AstKind::ExportSpecifier(_) => GrammarMapping::Emit(Node::ExportSpecifier),
            AstKind::BooleanLiteral(_)
            | AstKind::NullLiteral(_)
            | AstKind::NumericLiteral(_)
            | AstKind::StringLiteral(_)
            | AstKind::BigIntLiteral(_)
            | AstKind::RegExpLiteral(_) => GrammarMapping::Emit(Node::Literal),
            AstKind::JSXElement(_) => GrammarMapping::Emit(Node::JSXElement),
            AstKind::JSXOpeningElement(_) => GrammarMapping::Emit(Node::JSXOpeningElement),
            AstKind::JSXClosingElement(_) => GrammarMapping::Emit(Node::JSXClosingElement),
            AstKind::JSXFragment(_) => GrammarMapping::Emit(Node::JSXFragment),
            AstKind::JSXOpeningFragment(_) => GrammarMapping::Emit(Node::JSXOpeningFragment),
            AstKind::JSXClosingFragment(_) => GrammarMapping::Emit(Node::JSXClosingFragment),
            AstKind::JSXNamespacedName(_) => GrammarMapping::Emit(Node::JSXNamespacedName),
            AstKind::JSXMemberExpression(_) => GrammarMapping::Emit(Node::JSXMemberExpression),
            AstKind::JSXExpressionContainer(_) => {
                GrammarMapping::Emit(Node::JSXExpressionContainer)
            }
            AstKind::JSXEmptyExpression(_) => GrammarMapping::Emit(Node::JSXEmptyExpression),
            AstKind::JSXAttribute(_) => GrammarMapping::Emit(Node::JSXAttribute),
            AstKind::JSXSpreadAttribute(_) => GrammarMapping::Emit(Node::JSXSpreadAttribute),
            AstKind::JSXIdentifier(_) => GrammarMapping::Emit(Node::JSXIdentifier),
            AstKind::JSXSpreadChild(_) => GrammarMapping::Emit(Node::JSXSpreadChild),
            AstKind::JSXText(_) => GrammarMapping::Emit(Node::JSXText),
            AstKind::TSEnumDeclaration(_) => GrammarMapping::Emit(Node::TSEnumDeclaration),
            AstKind::TSEnumBody(_) => GrammarMapping::Emit(Node::TSEnumBody),
            AstKind::TSEnumMember(_) => GrammarMapping::Emit(Node::TSEnumMember),
            AstKind::TSTypeAnnotation(_) => GrammarMapping::Emit(Node::TSTypeAnnotation),
            AstKind::TSLiteralType(_) => GrammarMapping::Emit(Node::TSLiteralType),
            AstKind::TSConditionalType(_) => GrammarMapping::Emit(Node::TSConditionalType),
            AstKind::TSUnionType(_) => GrammarMapping::Emit(Node::TSUnionType),
            AstKind::TSIntersectionType(_) => GrammarMapping::Emit(Node::TSIntersectionType),
            AstKind::TSTypeOperator(_) => GrammarMapping::Emit(Node::TSTypeOperator),
            AstKind::TSArrayType(_) => GrammarMapping::Emit(Node::TSArrayType),
            AstKind::TSIndexedAccessType(_) => GrammarMapping::Emit(Node::TSIndexedAccessType),
            AstKind::TSTupleType(_) => GrammarMapping::Emit(Node::TSTupleType),
            AstKind::TSNamedTupleMember(_) => GrammarMapping::Emit(Node::TSNamedTupleMember),
            AstKind::TSOptionalType(_) => GrammarMapping::Emit(Node::TSOptionalType),
            AstKind::TSRestType(_) => GrammarMapping::Emit(Node::TSRestType),
            AstKind::TSAnyKeyword(_) => GrammarMapping::Emit(Node::TSAnyKeyword),
            AstKind::TSStringKeyword(_) => GrammarMapping::Emit(Node::TSStringKeyword),
            AstKind::TSBooleanKeyword(_) => GrammarMapping::Emit(Node::TSBooleanKeyword),
            AstKind::TSNumberKeyword(_) => GrammarMapping::Emit(Node::TSNumberKeyword),
            AstKind::TSNeverKeyword(_) => GrammarMapping::Emit(Node::TSNeverKeyword),
            AstKind::TSIntrinsicKeyword(_) => GrammarMapping::Emit(Node::TSIntrinsicKeyword),
            AstKind::TSUnknownKeyword(_) => GrammarMapping::Emit(Node::TSUnknownKeyword),
            AstKind::TSNullKeyword(_) => GrammarMapping::Emit(Node::TSNullKeyword),
            AstKind::TSUndefinedKeyword(_) => GrammarMapping::Emit(Node::TSUndefinedKeyword),
            AstKind::TSVoidKeyword(_) => GrammarMapping::Emit(Node::TSVoidKeyword),
            AstKind::TSSymbolKeyword(_) => GrammarMapping::Emit(Node::TSSymbolKeyword),
            AstKind::TSThisType(_) => GrammarMapping::Emit(Node::TSThisType),
            AstKind::TSObjectKeyword(_) => GrammarMapping::Emit(Node::TSObjectKeyword),
            AstKind::TSBigIntKeyword(_) => GrammarMapping::Emit(Node::TSBigIntKeyword),
            AstKind::TSTypeReference(_) => GrammarMapping::Emit(Node::TSTypeReference),
            AstKind::TSQualifiedName(_) | AstKind::TSImportTypeQualifiedName(_) => {
                GrammarMapping::Emit(Node::TSQualifiedName)
            }
            AstKind::TSTypeParameterInstantiation(_) => {
                GrammarMapping::Emit(Node::TSTypeParameterInstantiation)
            }
            AstKind::TSTypeParameter(_) => GrammarMapping::Emit(Node::TSTypeParameter),
            AstKind::TSTypeParameterDeclaration(_) => {
                GrammarMapping::Emit(Node::TSTypeParameterDeclaration)
            }
            AstKind::TSTypeAliasDeclaration(_) => {
                GrammarMapping::Emit(Node::TSTypeAliasDeclaration)
            }
            AstKind::TSClassImplements(_) => GrammarMapping::Emit(Node::TSClassImplements),
            AstKind::TSInterfaceDeclaration(_) => {
                GrammarMapping::Emit(Node::TSInterfaceDeclaration)
            }
            AstKind::TSInterfaceBody(_) => GrammarMapping::Emit(Node::TSInterfaceBody),
            AstKind::TSPropertySignature(_) => GrammarMapping::Emit(Node::TSPropertySignature),
            AstKind::TSIndexSignature(_) => GrammarMapping::Emit(Node::TSIndexSignature),
            AstKind::TSCallSignatureDeclaration(_) => {
                GrammarMapping::Emit(Node::TSCallSignatureDeclaration)
            }
            AstKind::TSMethodSignature(_) => GrammarMapping::Emit(Node::TSMethodSignature),
            AstKind::TSConstructSignatureDeclaration(_) => {
                GrammarMapping::Emit(Node::TSConstructSignatureDeclaration)
            }
            AstKind::TSInterfaceHeritage(_) => GrammarMapping::Emit(Node::TSInterfaceHeritage),
            AstKind::TSTypePredicate(_) => GrammarMapping::Emit(Node::TSTypePredicate),
            AstKind::TSModuleDeclaration(_) | AstKind::TSGlobalDeclaration(_) => {
                GrammarMapping::Emit(Node::TSModuleDeclaration)
            }
            AstKind::TSModuleBlock(_) => GrammarMapping::Emit(Node::TSModuleBlock),
            AstKind::TSTypeLiteral(_) => GrammarMapping::Emit(Node::TSTypeLiteral),
            AstKind::TSInferType(_) => GrammarMapping::Emit(Node::TSInferType),
            AstKind::TSTypeQuery(_) => GrammarMapping::Emit(Node::TSTypeQuery),
            AstKind::TSImportType(_) => GrammarMapping::Emit(Node::TSImportType),
            AstKind::TSFunctionType(_) => GrammarMapping::Emit(Node::TSFunctionType),
            AstKind::TSConstructorType(_) => GrammarMapping::Emit(Node::TSConstructorType),
            AstKind::TSMappedType(_) => GrammarMapping::Emit(Node::TSMappedType),
            AstKind::TSTemplateLiteralType(_) => GrammarMapping::Emit(Node::TSTemplateLiteralType),
            AstKind::TSAsExpression(_) => GrammarMapping::Emit(Node::TSAsExpression),
            AstKind::TSSatisfiesExpression(_) => GrammarMapping::Emit(Node::TSSatisfiesExpression),
            AstKind::TSTypeAssertion(_) => GrammarMapping::Emit(Node::TSTypeAssertion),
            AstKind::TSImportEqualsDeclaration(_) => {
                GrammarMapping::Emit(Node::TSImportEqualsDeclaration)
            }
            AstKind::TSExternalModuleReference(_) => {
                GrammarMapping::Emit(Node::TSExternalModuleReference)
            }
            AstKind::TSNonNullExpression(_) => GrammarMapping::Emit(Node::TSNonNullExpression),
            AstKind::Decorator(_) => GrammarMapping::Emit(Node::Decorator),
            AstKind::TSExportAssignment(_) => GrammarMapping::Emit(Node::TSExportAssignment),
            AstKind::TSNamespaceExportDeclaration(_) => {
                GrammarMapping::Emit(Node::TSNamespaceExportDeclaration)
            }
            AstKind::TSInstantiationExpression(_) => {
                GrammarMapping::Emit(Node::TSInstantiationExpression)
            }
        }
    };
}

/// Native parser production before grammar projection.
struct GrammarSchema<'a>(AstKind<'a>);

impl From<GrammarSchema<'_>> for GrammarMapping {
    fn from(schema: GrammarSchema<'_>) -> Self {
        map_ast_kind!(schema.0)
    }
}

/// Resolve a native production before deciding whether to visit its children.
pub(super) fn node_kind(kind: AstKind<'_>) -> GrammarMapping {
    GrammarSchema(kind).into()
}

/// Accept only known punctuation tokens.
const fn punctuator_token(kind: Lexeme) -> Token {
    assert!(
        matches!(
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
        ),
        stringify!(unknown punctuation token)
    );
    Token::Punctuator
}

/// Classify a lexeme by the standard token categories, refusing unknown future parser tokens.
pub(super) fn token_kind(kind: Lexeme) -> Token {
    if matches!(kind, Lexeme::True | Lexeme::False) {
        return Token::Boolean;
    }
    if matches!(kind, Lexeme::Null) {
        return Token::Null;
    }
    if matches!(kind, Lexeme::Let) {
        return Token::Keyword;
    }
    if matches!(kind, Lexeme::Await) {
        return Token::Identifier;
    }
    if matches!(kind, Lexeme::Str) {
        return Token::String;
    }
    if matches!(kind, Lexeme::RegExp) {
        return Token::RegularExpression;
    }
    if matches!(
        kind,
        Lexeme::NoSubstitutionTemplate
            | Lexeme::TemplateHead
            | Lexeme::TemplateMiddle
            | Lexeme::TemplateTail
    ) {
        return Token::Template;
    }
    if matches!(kind, Lexeme::PrivateIdentifier) {
        return Token::PrivateIdentifier;
    }
    if matches!(kind, Lexeme::JSXText) {
        return Token::JsxText;
    }
    if kind.is_number() {
        return Token::Numeric;
    }
    if kind.is_reserved_keyword() || kind.is_future_reserved_keyword() {
        return Token::Keyword;
    }
    if kind.is_identifier_or_keyword() {
        return Token::Identifier;
    }
    punctuator_token(kind)
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
/// Encode one parser event in the structural expression key.
pub(super) fn encode(shape: &mut String, source: &str, kind: AstKind<'_>) {
    let name = match node_kind(kind) {
        GrammarMapping::Emit(node) => <&'static str>::from(node),
        GrammarMapping::Transparent => "wrapper",
    };
    shape.push('(');
    shape.push_str(name);
    let detail = match (kind, kind.identifier_name()) {
        (AstKind::BinaryExpression(it), _) => it.operator.as_str(),
        (AstKind::LogicalExpression(it), _) => it.operator.as_str(),
        (AstKind::AssignmentExpression(it), _) => it.operator.as_str(),
        (AstKind::UnaryExpression(it), _) => it.operator.as_str(),
        (AstKind::UpdateExpression(it), _) => {
            shape.push(if it.prefix { 'p' } else { 's' });
            it.operator.as_str()
        }
        (AstKind::NumericLiteral(it), _) => {
            shape.push_str(":number:");
            shape.push_str(&it.value.to_bits().to_string());
            return;
        }
        (AstKind::BigIntLiteral(it), _) => {
            shape.push_str(":bigint");
            it.value.as_str()
        }
        (AstKind::StringLiteral(it), _) => {
            shape.push_str(":string");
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
            shape.push(if it.computed { '[' } else { '.' });
            match it.kind {
                PropertyKind::Init if it.method => "method",
                PropertyKind::Init => "init",
                PropertyKind::Get => "get",
                PropertyKind::Set => "set",
            }
        }
        (AstKind::MethodDefinition(it), _) => {
            shape.push(if it.r#static { 's' } else { 'i' });
            shape.push(if it.computed { '[' } else { '.' });
            match it.kind {
                MethodDefinitionKind::Constructor => "constructor",
                MethodDefinitionKind::Method => "method",
                MethodDefinitionKind::Get => "get",
                MethodDefinitionKind::Set => "set",
            }
        }
        (AstKind::PropertyDefinition(it), _) => {
            shape.push(if it.r#static { 's' } else { 'i' });
            if it.computed { "[]" } else { "." }
        }
        (AstKind::AccessorProperty(it), _) => {
            shape.push(if it.r#static { 's' } else { 'i' });
            if it.computed { "[]" } else { "." }
        }
        (AstKind::ArrowFunctionExpression(it), _) => {
            shape.push(if it.r#async { 'a' } else { 's' });
            if it.expression { "expression" } else { "block" }
        }
        (AstKind::YieldExpression(it), _) if it.delegate => "*",
        (AstKind::ImportMeta(_), _) => "import.meta",
        (AstKind::NewTarget(_), _) => "new.target",
        (AstKind::Function(it), _) => {
            if it.r#async {
                if it.generator { "async*" } else { "async" }
            } else if it.generator {
                "*"
            } else {
                ""
            }
        }
        (AstKind::CallExpression(it), _) if it.optional => "?.",
        (
            AstKind::BooleanLiteral(_)
            | AstKind::RegExpLiteral(_)
            | AstKind::TemplateElement(_)
            | AstKind::PrivateIdentifier(_)
            | AstKind::JSXText(_)
            | AstKind::JSXIdentifier(_),
            _,
        ) => kind.span().source_text(source),
        (_, Some(id)) => id.as_str(),
        (_, None) => "",
    };
    shape.push(':');
    shape.push_str(&detail.len().to_string());
    shape.push(':');
    shape.push_str(detail);
}
/// Expression forms with observable evaluation effects.
pub(super) fn effect(kind: AstKind<'_>) -> ScriptEffect {
    if matches!(
        kind,
        AstKind::ImportExpression(_)
            | AstKind::CallExpression(_)
            | AstKind::NewExpression(_)
            | AstKind::UpdateExpression(_)
            | AstKind::AssignmentExpression(_)
            | AstKind::AwaitExpression(_)
            | AstKind::YieldExpression(_)
            | AstKind::TaggedTemplateExpression(_)
    ) || matches!(kind, AstKind::UnaryExpression(expr) if expr.operator == UnaryOperator::Delete)
    {
        ScriptEffect::Observable
    } else {
        ScriptEffect::Pure
    }
}

/// Tag in the registered grammar.
type Tag = u16;
/// The grammar names operator tokens by lexical category.
pub(super) fn tag(kind: AstKind<'_>) -> Tag {
    let tag = if matches!(kind,AstKind::BinaryExpression(it) if it.operator.is_keyword())
        || matches!(kind,AstKind::UnaryExpression(it) if it.operator.is_keyword())
    {
        Kind::Token(Token::Keyword)
    } else if matches!(kind,AstKind::VariableDeclaration(it) if it.declare)
        || matches!(kind, AstKind::Function(it) if it.declare)
        || matches!(kind,AstKind::Class(it) if it.declare)
    {
        Kind::Node(Node::TSDeclareKeyword)
    } else if matches!(
        kind,
        AstKind::PrivateInExpression(_) | AstKind::VariableDeclaration(_)
    ) {
        Kind::Token(Token::Keyword)
    } else if matches!(
        kind,
        AstKind::BinaryExpression(_)
            | AstKind::LogicalExpression(_)
            | AstKind::UnaryExpression(_)
            | AstKind::UpdateExpression(_)
            | AstKind::AssignmentExpression(_)
    ) || matches!(kind,AstKind::Function(it) if it.generator && !it.r#async)
    {
        Kind::Token(Token::Punctuator)
    } else {
        return declaration_tag(kind);
    };
    syntax_types::kind_bits(tag).into()
}
/// Declaration modifiers and export keywords.
fn declaration_tag(kind: AstKind<'_>) -> Tag {
    let visibility = |access| match access {
        TSAccessibility::Private => Node::TSPrivateKeyword,
        TSAccessibility::Protected => Node::TSProtectedKeyword,
        TSAccessibility::Public => Node::TSPublicKeyword,
    };
    let tag = if matches!(kind,AstKind::Function(it) if it.r#async)
        || matches!(kind,AstKind::ArrowFunctionExpression(it) if it.r#async)
    {
        Kind::Node(Node::TSAsyncKeyword)
    } else if matches!(kind,AstKind::Class(it) if it.r#abstract) {
        Kind::Node(Node::TSAbstractKeyword)
    } else if let AstKind::MethodDefinition(it) = kind {
        if it.r#static {
            Kind::Node(Node::TSStaticKeyword)
        } else if let Some(value) = it.accessibility {
            Kind::Node(visibility(value))
        } else {
            return 0;
        }
    } else if let AstKind::PropertyDefinition(it) = kind {
        if it.r#static {
            Kind::Node(Node::TSStaticKeyword)
        } else if it.readonly {
            Kind::Node(Node::TSReadonlyKeyword)
        } else if it.declare {
            Kind::Node(Node::TSDeclareKeyword)
        } else if let Some(value) = it.accessibility {
            Kind::Node(visibility(value))
        } else {
            return 0;
        }
    } else if matches!(
        kind,
        AstKind::ExportNamedDeclaration(_)
            | AstKind::ExportAllDeclaration(_)
            | AstKind::ExportDefaultDeclaration(_)
    ) {
        Kind::Node(Node::TSExportKeyword)
    } else {
        return 0;
    };
    syntax_types::kind_bits(tag).into()
}

/// The filename selects one exact parser dialect.
pub(super) fn dialect(file: NameText<'_>) -> Result<SourceType, WalkError> {
    let source =
        SourceType::from_path(<&str>::from(file)).map_err(|_error| WalkError::Unsupported)?;
    Ok(if source.is_typescript() {
        source
    } else {
        source.with_jsx(source.is_javascript())
    })
}
