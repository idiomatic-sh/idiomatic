//! How each kind of the language's trees is shown: the source whose tree holds it, or the reason no relation reads it.
use super::contract::{KindName, KindSample, Sample, SampleText, Why};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::UNREAD_GRAMMAR;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Kind, PatternNode};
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

/// Exhaustive `Node -> Sample` mapping keeping `node_sample` compact.
macro_rules! map_node_sample {
    ($node:expr) => {
        match $node {
            Node::Program | Node::Identifier => Sample::Node(SampleText(include_str!(
                "../../tests/fixtures/relations/reference/input.ts"
            ))),
            Node::AccessorProperty
            | Node::AssignmentExpression
            | Node::ClassExpression
            | Node::FunctionExpression
            | Node::MethodDefinition
            | Node::NewExpression
            | Node::PropertyDefinition
            | Node::TSEmptyBodyFunctionExpression
            | Node::TSEnumMember
            | Node::TSMethodSignature => Sample::Node(SampleText(include_str!(
                "../../tests/fixtures/relations/syntax_tree/input.ts"
            ))),
            Node::ArrowFunctionExpression => Sample::Node(SampleText(include_str!(
                "../../tests/fixtures/suite/valid/TSTypeParameter-arrow-const-modifier.ts"
            ))),
            Node::BlockStatement | Node::FunctionDeclaration => Sample::Node(SampleText(
                include_str!("../../tests/fixtures/relations/scope/input.ts"),
            )),
            Node::CallExpression | Node::MemberExpression => Sample::Node(SampleText(
                include_str!("../../tests/fixtures/relations/static_call/input.ts"),
            )),
            Node::ClassDeclaration | Node::Decorator => Sample::Node(SampleText(include_str!(
                "../../tests/fixtures/relations/decorates/input.ts"
            ))),
            Node::ImportDeclaration | Node::ImportSpecifier => Sample::Node(SampleText(
                include_str!("../../tests/fixtures/relations/static_import/input.ts"),
            )),
            Node::ImportDefaultSpecifier => Sample::Node(SampleText(include_str!(
                "../../tests/fixtures/suite/valid/ImportDeclaration-default-and-named-many.ts"
            ))),
            Node::ImportNamespaceSpecifier => Sample::Node(SampleText(include_str!(
                "../../tests/fixtures/suite/valid/ImportDeclaration-assertion.ts"
            ))),
            Node::Literal | Node::VariableDeclarator => Sample::Node(SampleText(include_str!(
                "../../tests/fixtures/relations/defines/input.ts"
            ))),
            Node::TSDeclareFunction => Sample::Node(SampleText(include_str!(
                "../../tests/fixtures/suite/valid/TSDeclareFunction-async-ambient.ts"
            ))),
            Node::TSEnumDeclaration => Sample::Node(SampleText(include_str!(
                "../../tests/fixtures/suite/valid/TSEnumDeclaration-const.ts"
            ))),
            Node::TSInterfaceDeclaration => Sample::Node(SampleText(include_str!(
                "../../tests/fixtures/suite/valid/TSInterfaceDeclaration-empty.ts"
            ))),
            Node::TSModuleBlock | Node::TSModuleDeclaration => Sample::Node(SampleText(
                include_str!("../../tests/fixtures/suite/valid/TSModuleDeclaration-global.ts"),
            )),
            Node::TSPropertySignature | Node::TSQualifiedName => Sample::Node(SampleText(
                include_str!("../../tests/fixtures/corpus/TSTupleType.ts"),
            )),
            Node::TSTypeAliasDeclaration | Node::TSTypeParameter => {
                Sample::Node(SampleText(include_str!(
                    "../../tests/fixtures/suite/valid/TSTypeAliasDeclaration-type-param-many.ts"
                )))
            }
            Node::TSTypeAnnotation => Sample::Node(SampleText(include_str!(
                "../../tests/fixtures/relations/annotates/input.ts"
            ))),
            Node::ArrayExpression
            | Node::ArrayPattern
            | Node::AssignmentPattern
            | Node::AwaitExpression
            | Node::BinaryExpression
            | Node::BreakStatement
            | Node::CatchClause
            | Node::ChainExpression
            | Node::ClassBody
            | Node::ConditionalExpression
            | Node::ContinueStatement
            | Node::DebuggerStatement
            | Node::DoWhileStatement
            | Node::EmptyStatement
            | Node::ExportAllDeclaration
            | Node::ExportDefaultDeclaration
            | Node::ExportNamedDeclaration
            | Node::ExportSpecifier
            | Node::ExpressionStatement
            | Node::ForInStatement
            | Node::ForOfStatement
            | Node::ForStatement
            | Node::IfStatement
            | Node::ImportAttribute
            | Node::ImportExpression
            | Node::JSXAttribute
            | Node::JSXClosingElement
            | Node::JSXClosingFragment
            | Node::JSXElement
            | Node::JSXEmptyExpression
            | Node::JSXExpressionContainer
            | Node::JSXFragment
            | Node::JSXIdentifier
            | Node::JSXMemberExpression
            | Node::JSXNamespacedName
            | Node::JSXOpeningElement
            | Node::JSXOpeningFragment
            | Node::JSXSpreadAttribute
            | Node::JSXSpreadChild
            | Node::JSXText
            | Node::LabeledStatement
            | Node::LogicalExpression
            | Node::MetaProperty
            | Node::ObjectExpression
            | Node::ObjectPattern
            | Node::PrivateIdentifier
            | Node::Property
            | Node::RestElement
            | Node::ReturnStatement
            | Node::SequenceExpression
            | Node::SpreadElement
            | Node::StaticBlock
            | Node::Super
            | Node::SwitchCase
            | Node::SwitchStatement
            | Node::TaggedTemplateExpression
            | Node::TemplateElement
            | Node::TemplateLiteral
            | Node::ThisExpression
            | Node::ThrowStatement
            | Node::TryStatement
            | Node::UnaryExpression
            | Node::UpdateExpression
            | Node::VariableDeclaration
            | Node::WhileStatement
            | Node::WithStatement
            | Node::YieldExpression
            | Node::TSAbstractAccessorProperty
            | Node::TSAbstractKeyword
            | Node::TSAbstractMethodDefinition
            | Node::TSAbstractPropertyDefinition
            | Node::TSAnyKeyword
            | Node::TSArrayType
            | Node::TSAsExpression
            | Node::TSAsyncKeyword
            | Node::TSBigIntKeyword
            | Node::TSBooleanKeyword
            | Node::TSCallSignatureDeclaration
            | Node::TSClassImplements
            | Node::TSConditionalType
            | Node::TSConstructorType
            | Node::TSConstructSignatureDeclaration
            | Node::TSDeclareKeyword
            | Node::TSEnumBody
            | Node::TSExportAssignment
            | Node::TSExportKeyword
            | Node::TSExternalModuleReference
            | Node::TSFunctionType
            | Node::TSImportEqualsDeclaration
            | Node::TSImportType
            | Node::TSIndexedAccessType
            | Node::TSIndexSignature
            | Node::TSInferType
            | Node::TSInstantiationExpression
            | Node::TSInterfaceBody
            | Node::TSInterfaceHeritage
            | Node::TSIntersectionType
            | Node::TSIntrinsicKeyword
            | Node::TSLiteralType
            | Node::TSMappedType
            | Node::TSNamedTupleMember
            | Node::TSNamespaceExportDeclaration
            | Node::TSNeverKeyword
            | Node::TSNonNullExpression
            | Node::TSNullKeyword
            | Node::TSNumberKeyword
            | Node::TSObjectKeyword
            | Node::TSOptionalType
            | Node::TSParameterProperty
            | Node::TSPrivateKeyword
            | Node::TSProtectedKeyword
            | Node::TSPublicKeyword
            | Node::TSReadonlyKeyword
            | Node::TSRestType
            | Node::TSSatisfiesExpression
            | Node::TSStaticKeyword
            | Node::TSStringKeyword
            | Node::TSSymbolKeyword
            | Node::TSTemplateLiteralType
            | Node::TSThisType
            | Node::TSTupleType
            | Node::TSTypeAssertion
            | Node::TSTypeLiteral
            | Node::TSTypeOperator
            | Node::TSTypeParameterDeclaration
            | Node::TSTypeParameterInstantiation
            | Node::TSTypePredicate
            | Node::TSTypeQuery
            | Node::TSTypeReference
            | Node::TSUndefinedKeyword
            | Node::TSUnionType
            | Node::TSUnknownKeyword
            | Node::TSVoidKeyword => Sample::Unread(Why(UNREAD_GRAMMAR)),
        }
    };
}

/// How the language shows a `Node` kind, or the reason no relation reads it.
const fn node_sample(node: Node) -> Sample {
    map_node_sample!(node)
}

/// How the language shows a `Token`, `Extra`, or `PatternNode` kind.
const fn non_node_sample(kind: Kind) -> Sample {
    match kind {
        Kind::Node(node) => node_sample(node),
        Kind::Token(Token::Line) => Sample::Token(SampleText(include_str!(
            "../../tests/fixtures/relations/comment/input.ts"
        ))),
        Kind::Token(
            Token::Boolean
            | Token::Identifier
            | Token::JsxIdentifier
            | Token::PrivateIdentifier
            | Token::JsxText
            | Token::Keyword
            | Token::Null
            | Token::Numeric
            | Token::Punctuator
            | Token::RegularExpression
            | Token::String
            | Token::Template
            | Token::Block,
        )
        | Kind::Extra(Extra::Whitespace | Extra::Error) => Sample::Unread(Why(UNREAD_GRAMMAR)),
        Kind::Extra(Extra::Hashbang) => Sample::Token(SampleText(include_str!(
            "../../tests/fixtures/relations/syntax_tree/input.ts"
        ))),
        Kind::Pattern(
            PatternNode::Pattern
            | PatternNode::Disjunction
            | PatternNode::Alternative
            | PatternNode::BoundaryAssertion
            | PatternNode::LookAroundAssertion
            | PatternNode::Quantifier
            | PatternNode::Character
            | PatternNode::Dot
            | PatternNode::CharacterClassEscape
            | PatternNode::UnicodePropertyEscape
            | PatternNode::CharacterClass
            | PatternNode::CharacterClassRange
            | PatternNode::ClassStringDisjunction
            | PatternNode::ClassString
            | PatternNode::CapturingGroup
            | PatternNode::IgnoreGroup
            | PatternNode::IndexedReference
            | PatternNode::NamedReference,
        ) => Sample::Node(SampleText(include_str!(
            "../../tests/fixtures/relations/pattern_syntax/input.ts"
        ))),
    }
}

/// How the language shows a kind of its trees: the source whose tree holds it, or the reason no relation models it.
#[must_use = "caller inspects the sample or unread reason for this kind"]
pub(crate) const fn sample(kind: Kind) -> Sample {
    non_node_sample(kind)
}
