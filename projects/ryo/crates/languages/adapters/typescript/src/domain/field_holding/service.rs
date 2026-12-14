//! Implementation of `FieldHoldingServicePort`: TypeScript-ESTree property roles split by grammatical category.

use super::interface::FieldHoldingServicePort;
use crate::domain::field_placing::interface::FieldPlacingServicePort;
use crate::domain::fields::constants::{
    ARROW, AS, COLON, DOT, EQUALS, EXTENDS, FROM, IN, OPEN_PARENTHESIS, SEMICOLON,
};
use crate::domain::fields::types::{ChildFamily, ChildIndex, Field, Lastness, Sharing};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;

/// Classifies fields for a single worker.
#[derive(Clone, Debug)]
pub(super) struct FieldHoldingService<I, P> {
    /// Recorder owned by the worker.
    instruments: I,
    /// Placement of siblings and markers.
    placing: P,
}

/// Single-property holders whose placed children all share one role.
const fn uniform_role(holder: Node) -> Option<Field> {
    if matches!(
        holder,
        Node::Program
            | Node::BlockStatement
            | Node::ClassBody
            | Node::StaticBlock
            | Node::TSInterfaceBody
            | Node::TSModuleBlock
    ) {
        return Some(Field::Body);
    }
    if matches!(holder, Node::ArrayExpression | Node::ArrayPattern) {
        return Some(Field::Elements);
    }
    if matches!(holder, Node::ObjectExpression | Node::ObjectPattern) {
        return Some(Field::Properties);
    }
    if matches!(holder, Node::SequenceExpression) {
        return Some(Field::Expressions);
    }
    if matches!(holder, Node::TSEnumBody | Node::TSTypeLiteral) {
        return Some(Field::Members);
    }
    if matches!(holder, Node::TSTupleType) {
        return Some(Field::ElementTypes);
    }
    if matches!(holder, Node::TSUnionType | Node::TSIntersectionType) {
        return Some(Field::Types);
    }
    if matches!(holder, Node::VariableDeclaration) {
        return Some(Field::Declarations);
    }
    if matches!(holder, Node::ExportDefaultDeclaration) {
        return Some(Field::Declaration);
    }
    if matches!(
        holder,
        Node::ChainExpression
            | Node::Decorator
            | Node::ExpressionStatement
            | Node::JSXExpressionContainer
            | Node::JSXSpreadChild
            | Node::TSExportAssignment
            | Node::TSExternalModuleReference
            | Node::TSNonNullExpression
            | Node::TSClassImplements
            | Node::TSInterfaceHeritage
            | Node::TSInstantiationExpression
    ) {
        return Some(Field::Expression);
    }
    if matches!(
        holder,
        Node::AwaitExpression
            | Node::ReturnStatement
            | Node::ThrowStatement
            | Node::SpreadElement
            | Node::RestElement
            | Node::UnaryExpression
            | Node::UpdateExpression
            | Node::YieldExpression
            | Node::JSXSpreadAttribute
    ) {
        return Some(Field::Argument);
    }
    uniform_single_role(holder)
}

/// Additional single-property holders (split from `uniform_role` for readability).
const fn uniform_single_role(holder: Node) -> Option<Field> {
    if matches!(holder, Node::BreakStatement | Node::ContinueStatement) {
        return Some(Field::Label);
    }
    if matches!(holder, Node::TSArrayType) {
        return Some(Field::ElementType);
    }
    if matches!(
        holder,
        Node::TSOptionalType | Node::TSRestType | Node::TSTypeOperator | Node::TSTypeAnnotation
    ) {
        return Some(Field::TypeAnnotation);
    }
    if matches!(holder, Node::TSLiteralType) {
        return Some(Field::Literal);
    }
    if matches!(holder, Node::TSInferType) {
        return Some(Field::TypeParameter);
    }
    if matches!(holder, Node::TSNamespaceExportDeclaration) {
        return Some(Field::Id);
    }
    if matches!(holder, Node::TSParameterProperty) {
        return Some(Field::Parameter);
    }
    if matches!(holder, Node::TSTypeReference) {
        return Some(Field::TypeName);
    }
    if matches!(holder, Node::TSTypeQuery) {
        return Some(Field::ExprName);
    }
    if matches!(holder, Node::JSXClosingElement) {
        return Some(Field::Name);
    }
    if matches!(
        holder,
        Node::ImportDefaultSpecifier | Node::ImportNamespaceSpecifier
    ) {
        return Some(Field::Local);
    }
    if matches!(holder, Node::TSIndexSignature) {
        return Some(Field::Parameters);
    }
    if matches!(holder, Node::TSPropertySignature) {
        return Some(Field::Key);
    }
    if matches!(holder, Node::TSTypePredicate) {
        return Some(Field::ParameterName);
    }
    if matches!(
        holder,
        Node::TSCallSignatureDeclaration
            | Node::TSConstructSignatureDeclaration
            | Node::TSFunctionType
            | Node::TSConstructorType
            | Node::TSTypeParameterDeclaration
            | Node::TSTypeParameterInstantiation
    ) {
        return Some(Field::Params);
    }
    None
}

/// Holders whose child roles depend strictly on placed sibling ordinal.
const fn positional_roles(holder: Node) -> Option<&'static [Field]> {
    if matches!(
        holder,
        Node::AssignmentExpression
            | Node::BinaryExpression
            | Node::LogicalExpression
            | Node::AssignmentPattern
            | Node::TSQualifiedName
    ) {
        return Some(&[Field::Left, Field::Right]);
    }
    if matches!(holder, Node::ConditionalExpression | Node::IfStatement) {
        return Some(&[Field::Test, Field::Consequent, Field::Alternate]);
    }
    if matches!(holder, Node::MemberExpression | Node::JSXMemberExpression) {
        return Some(&[Field::Object, Field::Property]);
    }
    if matches!(holder, Node::WhileStatement) {
        return Some(&[Field::Test, Field::Body]);
    }
    if matches!(holder, Node::DoWhileStatement) {
        return Some(&[Field::Body, Field::Test]);
    }
    if matches!(holder, Node::WithStatement) {
        return Some(&[Field::Object, Field::Body]);
    }
    if matches!(holder, Node::LabeledStatement) {
        return Some(&[Field::Label, Field::Body]);
    }
    if matches!(holder, Node::ForInStatement | Node::ForOfStatement) {
        return Some(&[Field::Left, Field::Right, Field::Body]);
    }
    if matches!(holder, Node::ImportSpecifier) {
        return Some(&[Field::Imported, Field::Local]);
    }
    if matches!(
        holder,
        Node::ImportAttribute
            | Node::PropertyDefinition
            | Node::AccessorProperty
            | Node::TSAbstractPropertyDefinition
            | Node::TSAbstractAccessorProperty
    ) {
        return Some(&[Field::Key, Field::Value]);
    }
    positional_type_and_call_roles(holder)
}

/// Additional ordinal-based holders (declarations, types, calls, JSX).
const fn positional_type_and_call_roles(holder: Node) -> Option<&'static [Field]> {
    if matches!(holder, Node::JSXAttribute) {
        return Some(&[Field::Name, Field::Value]);
    }
    if matches!(holder, Node::JSXNamespacedName) {
        return Some(&[Field::Namespace, Field::Name]);
    }
    if matches!(holder, Node::ImportExpression) {
        return Some(&[Field::Source, Field::Options]);
    }
    if matches!(holder, Node::VariableDeclarator) {
        return Some(&[Field::Id, Field::Init]);
    }
    if matches!(holder, Node::TSEnumMember) {
        return Some(&[Field::Id, Field::Initializer]);
    }
    if matches!(holder, Node::TSImportEqualsDeclaration) {
        return Some(&[Field::Id, Field::ModuleReference]);
    }
    if matches!(holder, Node::TSIndexedAccessType) {
        return Some(&[Field::ObjectType, Field::IndexType]);
    }
    if matches!(holder, Node::TSNamedTupleMember) {
        return Some(&[Field::Label, Field::ElementType]);
    }
    if matches!(holder, Node::TSConditionalType) {
        return Some(&[
            Field::CheckType,
            Field::ExtendsType,
            Field::TrueType,
            Field::FalseType,
        ]);
    }
    if matches!(holder, Node::TSAsExpression | Node::TSSatisfiesExpression) {
        return Some(&[Field::Expression, Field::TypeAnnotation]);
    }
    if matches!(holder, Node::TSTypeAssertion) {
        return Some(&[Field::TypeAnnotation, Field::Expression]);
    }
    if matches!(holder, Node::TSTypeAliasDeclaration) {
        return Some(&[Field::Id, Field::TypeAnnotation]);
    }
    if matches!(holder, Node::TaggedTemplateExpression) {
        return Some(&[Field::Tag, Field::Quasi]);
    }
    if matches!(holder, Node::JSXOpeningElement) {
        return Some(&[Field::Name, Field::Attributes]);
    }
    if matches!(holder, Node::MetaProperty) {
        return Some(&[Field::Meta, Field::Property]);
    }
    None
}

impl<I, P> FieldHoldingService<I, P>
where
    I: ryo_language::Instruments,
    P: FieldPlacingServicePort<Instruments = I>,
{
    /// Bind the worker recorder and placement service.
    pub(super) const fn new(instruments: I, placing: P) -> Self {
        Self {
            instruments,
            placing,
        }
    }

    /// The role of a child of a property: the default of a shorthand pattern (`{ a = 1 }`) is its value and the name beside it its key,
    /// though the wider default comes first; any other child is the key, then the value.
    fn property(&self, family: &ChildFamily<'_>, at: ChildIndex, child: Kind) -> Field {
        let defaulted = family.kinds.contains(&Kind::Node(Node::AssignmentPattern));
        if child == Kind::Node(Node::AssignmentPattern) {
            Field::Value
        } else if defaulted {
            Field::Key
        } else {
            self.placing
                .placed_nth(family, at, &[Field::Key, Field::Value])
        }
    }

    /// The role of a child of an export specifier: `export { a }` holds one name in both properties, the two nodes of one range, which
    /// TypeScript-ESTree orders `exported` first; `export { a as b }` writes the local name first.
    fn export_specifier(&self, family: &ChildFamily<'_>, at: ChildIndex) -> Field {
        match self.placing.sharing(family, at) {
            Sharing::Shared => {
                self.placing
                    .placed_nth(family, at, &[Field::Exported, Field::Local])
            }
            Sharing::Apart => self
                .placing
                .placed_nth(family, at, &[Field::Local, Field::Exported]),
        }
    }

    /// Holders whose child roles depend on child kind or preceding marker tokens (templates, imports, control flow).
    fn held_structured(
        &self,
        family: &ChildFamily<'_>,
        at: ChildIndex,
        holder: Node,
        child: Kind,
    ) -> Option<Field> {
        let placing = &self.placing;
        if matches!(holder, Node::TemplateLiteral) {
            return Some(placing.by_kind(
                child,
                &[placing.kinded(Node::TemplateElement, Field::Quasis)],
                Field::Expressions,
            ));
        }
        if matches!(holder, Node::TSTemplateLiteralType) {
            return Some(placing.by_kind(
                child,
                &[placing.kinded(Node::TemplateElement, Field::Quasis)],
                Field::Types,
            ));
        }
        if matches!(holder, Node::SwitchStatement) {
            return Some(placing.by_kind(
                child,
                &[placing.kinded(Node::SwitchCase, Field::Cases)],
                Field::Discriminant,
            ));
        }
        if matches!(holder, Node::SwitchCase) {
            return Some(placing.by_marker(
                family,
                at,
                &[placing.marked(COLON, Field::Consequent)],
                Field::Test,
            ));
        }
        if matches!(holder, Node::ImportDeclaration) {
            return Some(placing.by_kind(
                child,
                &[
                    placing.kinded(Node::ImportSpecifier, Field::Specifiers),
                    placing.kinded(Node::ImportDefaultSpecifier, Field::Specifiers),
                    placing.kinded(Node::ImportNamespaceSpecifier, Field::Specifiers),
                    placing.kinded(Node::ImportAttribute, Field::Attributes),
                ],
                Field::Source,
            ));
        }
        if matches!(holder, Node::ExportNamedDeclaration) {
            return Some(placing.by_kind(
                child,
                &[
                    placing.kinded(Node::ExportSpecifier, Field::Specifiers),
                    placing.kinded(Node::ImportAttribute, Field::Attributes),
                ],
                placing.by_marker(
                    family,
                    at,
                    &[placing.marked(FROM, Field::Source)],
                    Field::Declaration,
                ),
            ));
        }
        if matches!(holder, Node::ExportAllDeclaration) {
            return Some(placing.by_kind(
                child,
                &[placing.kinded(Node::ImportAttribute, Field::Attributes)],
                placing.by_marker(
                    family,
                    at,
                    &[placing.marked(FROM, Field::Source)],
                    Field::Exported,
                ),
            ));
        }
        self.held_clauses(family, at, holder, child)
    }

    /// Clauses, methods, and loop holders whose roles depend on lastness or markers.
    fn held_clauses(
        &self,
        family: &ChildFamily<'_>,
        at: ChildIndex,
        holder: Node,
        child: Kind,
    ) -> Option<Field> {
        let placing = &self.placing;
        if matches!(holder, Node::ExportSpecifier) {
            return Some(self.export_specifier(family, at));
        }
        if matches!(holder, Node::Property) {
            return Some(self.property(family, at, child));
        }
        if matches!(
            holder,
            Node::MethodDefinition | Node::TSAbstractMethodDefinition
        ) {
            return Some(match placing.place(family, at).lastness {
                Lastness::Last => Field::Value,
                Lastness::NotLast => Field::Key,
            });
        }
        if matches!(holder, Node::TSModuleDeclaration) {
            return Some(placing.by_kind(
                child,
                &[placing.kinded(Node::TSModuleBlock, Field::Body)],
                Field::Id,
            ));
        }
        if matches!(holder, Node::TSEnumDeclaration) {
            return Some(placing.by_kind(
                child,
                &[placing.kinded(Node::TSEnumBody, Field::Body)],
                Field::Id,
            ));
        }
        if matches!(holder, Node::CatchClause) {
            return Some(placing.by_kind(
                child,
                &[placing.kinded(Node::BlockStatement, Field::Body)],
                Field::Param,
            ));
        }
        if matches!(holder, Node::TryStatement) {
            return Some(placing.by_kind(
                child,
                &[placing.kinded(Node::CatchClause, Field::Handler)],
                placing.placed_nth(family, at, &[Field::Block, Field::Finalizer]),
            ));
        }
        if matches!(holder, Node::ForStatement) {
            return Some(match placing.place(family, at).lastness {
                Lastness::Last => Field::Body,
                Lastness::NotLast => placing.nth(
                    &[Field::Init, Field::Test, Field::Update],
                    placing.count_before(family, at, SEMICOLON),
                ),
            });
        }
        None
    }

    /// Holders whose child roles depend on function/class/type/JSX markers and child kinds.
    fn held_declarations(
        &self,
        family: &ChildFamily<'_>,
        at: ChildIndex,
        holder: Node,
        child: Kind,
    ) -> Field {
        let placing = &self.placing;
        if matches!(holder, Node::ArrowFunctionExpression) {
            return placing.by_marker(
                family,
                at,
                &[placing.marked(ARROW, Field::Body)],
                Field::Params,
            );
        }
        if matches!(
            holder,
            Node::FunctionDeclaration
                | Node::FunctionExpression
                | Node::TSDeclareFunction
                | Node::TSEmptyBodyFunctionExpression
        ) {
            return placing.by_kind(
                child,
                &[placing.kinded(Node::BlockStatement, Field::Body)],
                placing.by_marker(
                    family,
                    at,
                    &[placing.marked(OPEN_PARENTHESIS, Field::Params)],
                    Field::Id,
                ),
            );
        }
        if matches!(holder, Node::TSMethodSignature) {
            return placing.by_marker(
                family,
                at,
                &[placing.marked(OPEN_PARENTHESIS, Field::Params)],
                Field::Key,
            );
        }
        if matches!(holder, Node::ClassDeclaration | Node::ClassExpression) {
            return placing.by_kind(
                child,
                &[
                    placing.kinded(Node::ClassBody, Field::Body),
                    placing.kinded(Node::TSClassImplements, Field::Implements),
                ],
                placing.by_marker(
                    family,
                    at,
                    &[placing.marked(EXTENDS, Field::SuperClass)],
                    Field::Id,
                ),
            );
        }
        self.held_types_and_jsx(family, at, holder, child)
    }

    /// TypeScript type declarations and JSX holders.
    fn held_types_and_jsx(
        &self,
        family: &ChildFamily<'_>,
        at: ChildIndex,
        holder: Node,
        child: Kind,
    ) -> Field {
        let placing = &self.placing;
        if matches!(holder, Node::TSInterfaceDeclaration) {
            return placing.by_kind(
                child,
                &[
                    placing.kinded(Node::TSInterfaceBody, Field::Body),
                    placing.kinded(Node::TSInterfaceHeritage, Field::Extends),
                ],
                Field::Id,
            );
        }
        if matches!(holder, Node::TSImportType) {
            return placing.by_kind(
                child,
                &[placing.kinded(Node::ObjectExpression, Field::Options)],
                placing.by_marker(
                    family,
                    at,
                    &[placing.marked(DOT, Field::Qualifier)],
                    Field::Source,
                ),
            );
        }
        if matches!(holder, Node::TSMappedType) {
            return placing.by_marker(
                family,
                at,
                &[
                    placing.marked(COLON, Field::TypeAnnotation),
                    placing.marked(AS, Field::NameType),
                    placing.marked(IN, Field::Constraint),
                ],
                Field::Key,
            );
        }
        if matches!(holder, Node::JSXElement) {
            return placing.by_kind(
                child,
                &[
                    placing.kinded(Node::JSXOpeningElement, Field::OpeningElement),
                    placing.kinded(Node::JSXClosingElement, Field::ClosingElement),
                ],
                Field::Children,
            );
        }
        if matches!(holder, Node::JSXFragment) {
            return placing.by_kind(
                child,
                &[
                    placing.kinded(Node::JSXOpeningFragment, Field::OpeningFragment),
                    placing.kinded(Node::JSXClosingFragment, Field::ClosingFragment),
                ],
                Field::Children,
            );
        }
        Field::None
    }
}
impl<I, P> FieldHoldingServicePort for FieldHoldingService<I, P>
where
    I: ryo_language::Instruments,
    P: FieldPlacingServicePort<Instruments = I>,
{
    type Instruments = I;

    fn type_parameter(&self, family: &ChildFamily<'_>, at: ChildIndex) -> Field {
        let placing = &self.placing;
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(FieldHoldingService.type_parameter)
            )));
        let field = placing.by_marker(
            family,
            at,
            &[
                placing.marked(EQUALS, Field::Default),
                placing.marked(EXTENDS, Field::Constraint),
            ],
            Field::Name,
        );
        self.instruments.leave(mark, &[]);
        field
    }
    fn held(&self, family: &ChildFamily<'_>, at: ChildIndex, holder: Node, child: Kind) -> Field {
        if let Some(role) = uniform_role(holder) {
            return role;
        }
        if let Some(roles) = positional_roles(holder) {
            return self.placing.placed_nth(family, at, roles);
        }
        if let Some(role) = self.held_structured(family, at, holder, child) {
            return role;
        }
        if matches!(holder, Node::TSTypeParameter) {
            return self.type_parameter(family, at);
        }
        self.held_declarations(family, at, holder, child)
    }
}
