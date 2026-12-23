//! Implementation of `FieldHoldingServicePort`: TypeScript-ESTree property roles split by grammatical category.
use super::interface::FieldHoldingServicePort;
use crate::domain::field_placing::interface::FieldPlacingServicePort;
use crate::domain::fields::types::{
    ChildFamily, ChildIndex, Field, FieldAssignment, Lastness, Ordinal, Sharing,
};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use ryo_language::Instruments;
use ryo_language::PointName;

/// Classifies fields for a single worker.
#[derive(Clone, Debug)]
pub(super) struct FieldHoldingService<I, P> {
    /// Recorder owned by the worker.
    instruments: I,
    /// Placement of siblings and clauses.
    placing: P,
}

/// Single-property holders whose placed children all share one role.
const fn uniform_role(holder: Node) -> FieldAssignment {
    if matches!(
        holder,
        Node::Program
            | Node::BlockStatement
            | Node::ClassBody
            | Node::StaticBlock
            | Node::TSInterfaceBody
            | Node::TSModuleBlock
    ) {
        return FieldAssignment::Uniform(Field::Body);
    }
    if matches!(holder, Node::ArrayExpression | Node::ArrayPattern) {
        return FieldAssignment::Uniform(Field::Elements);
    }
    if matches!(holder, Node::ObjectExpression | Node::ObjectPattern) {
        return FieldAssignment::Uniform(Field::Properties);
    }
    if matches!(holder, Node::SequenceExpression) {
        return FieldAssignment::Uniform(Field::Expressions);
    }
    if matches!(holder, Node::TSEnumBody | Node::TSTypeLiteral) {
        return FieldAssignment::Uniform(Field::Members);
    }
    if matches!(holder, Node::TSTupleType) {
        return FieldAssignment::Uniform(Field::ElementTypes);
    }
    if matches!(holder, Node::TSUnionType | Node::TSIntersectionType) {
        return FieldAssignment::Uniform(Field::Types);
    }
    if matches!(holder, Node::VariableDeclaration) {
        return FieldAssignment::Uniform(Field::Declarations);
    }
    if matches!(holder, Node::ExportDefaultDeclaration) {
        return FieldAssignment::Uniform(Field::Declaration);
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
        return FieldAssignment::Uniform(Field::Expression);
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
        return FieldAssignment::Uniform(Field::Argument);
    }
    uniform_single_role(holder)
}

/// Additional single-property holders (split from `uniform_role` for readability).
const fn uniform_single_role(holder: Node) -> FieldAssignment {
    if matches!(holder, Node::BreakStatement | Node::ContinueStatement) {
        return FieldAssignment::Uniform(Field::Label);
    }
    if matches!(holder, Node::TSArrayType) {
        return FieldAssignment::Uniform(Field::ElementType);
    }
    if matches!(
        holder,
        Node::TSOptionalType | Node::TSRestType | Node::TSTypeOperator | Node::TSTypeAnnotation
    ) {
        return FieldAssignment::Uniform(Field::TypeAnnotation);
    }
    if matches!(holder, Node::TSLiteralType) {
        return FieldAssignment::Uniform(Field::Literal);
    }
    if matches!(holder, Node::TSInferType) {
        return FieldAssignment::Uniform(Field::TypeParameter);
    }
    if matches!(holder, Node::TSNamespaceExportDeclaration) {
        return FieldAssignment::Uniform(Field::Id);
    }
    if matches!(holder, Node::TSParameterProperty) {
        return FieldAssignment::Uniform(Field::Parameter);
    }
    if matches!(holder, Node::TSTypeReference) {
        return FieldAssignment::Uniform(Field::TypeName);
    }
    if matches!(holder, Node::TSTypeQuery) {
        return FieldAssignment::Uniform(Field::ExprName);
    }
    if matches!(holder, Node::JSXClosingElement) {
        return FieldAssignment::Uniform(Field::Name);
    }
    if matches!(
        holder,
        Node::ImportDefaultSpecifier | Node::ImportNamespaceSpecifier
    ) {
        return FieldAssignment::Uniform(Field::Local);
    }
    if matches!(holder, Node::TSIndexSignature) {
        return FieldAssignment::Uniform(Field::Parameters);
    }
    if matches!(holder, Node::TSPropertySignature) {
        return FieldAssignment::Uniform(Field::Key);
    }
    if matches!(holder, Node::TSTypePredicate) {
        return FieldAssignment::Uniform(Field::ParameterName);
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
        return FieldAssignment::Uniform(Field::Params);
    }
    FieldAssignment::Contextual
}

/// Holders whose child roles depend strictly on placed sibling ordinal.
const fn positional_roles(holder: Node) -> &'static [Field] {
    if matches!(
        holder,
        Node::AssignmentExpression
            | Node::BinaryExpression
            | Node::LogicalExpression
            | Node::AssignmentPattern
            | Node::TSQualifiedName
    ) {
        return &[Field::Left, Field::Right];
    }
    if matches!(holder, Node::ConditionalExpression | Node::IfStatement) {
        return &[Field::Test, Field::Consequent, Field::Alternate];
    }
    if matches!(holder, Node::MemberExpression | Node::JSXMemberExpression) {
        return &[Field::Object, Field::Property];
    }
    if matches!(holder, Node::WhileStatement) {
        return &[Field::Test, Field::Body];
    }
    if matches!(holder, Node::DoWhileStatement) {
        return &[Field::Body, Field::Test];
    }
    if matches!(holder, Node::WithStatement) {
        return &[Field::Object, Field::Body];
    }
    if matches!(holder, Node::LabeledStatement) {
        return &[Field::Label, Field::Body];
    }
    if matches!(holder, Node::ForInStatement | Node::ForOfStatement) {
        return &[Field::Left, Field::Right, Field::Body];
    }
    if matches!(holder, Node::ImportSpecifier) {
        return &[Field::Imported, Field::Local];
    }
    if matches!(
        holder,
        Node::ImportAttribute
            | Node::PropertyDefinition
            | Node::AccessorProperty
            | Node::TSAbstractPropertyDefinition
            | Node::TSAbstractAccessorProperty
    ) {
        return &[Field::Key, Field::Value];
    }
    positional_type_and_call_roles(holder)
}

/// Additional ordinal-based holders (declarations, types, calls, JSX).
const fn positional_type_and_call_roles(holder: Node) -> &'static [Field] {
    if matches!(holder, Node::JSXAttribute) {
        return &[Field::Name, Field::Value];
    }
    if matches!(holder, Node::JSXNamespacedName) {
        return &[Field::Namespace, Field::Name];
    }
    if matches!(holder, Node::ImportExpression) {
        return &[Field::Source, Field::Options];
    }
    if matches!(holder, Node::VariableDeclarator) {
        return &[Field::Id, Field::Init];
    }
    if matches!(holder, Node::TSEnumMember) {
        return &[Field::Id, Field::Initializer];
    }
    if matches!(holder, Node::TSImportEqualsDeclaration) {
        return &[Field::Id, Field::ModuleReference];
    }
    if matches!(holder, Node::TSIndexedAccessType) {
        return &[Field::ObjectType, Field::IndexType];
    }
    if matches!(holder, Node::TSNamedTupleMember) {
        return &[Field::Label, Field::ElementType];
    }
    if matches!(holder, Node::TSConditionalType) {
        return &[
            Field::CheckType,
            Field::ExtendsType,
            Field::TrueType,
            Field::FalseType,
        ];
    }
    if matches!(holder, Node::TSAsExpression | Node::TSSatisfiesExpression) {
        return &[Field::Expression, Field::TypeAnnotation];
    }
    if matches!(holder, Node::TSTypeAssertion) {
        return &[Field::TypeAnnotation, Field::Expression];
    }
    if matches!(holder, Node::TSTypeAliasDeclaration) {
        return &[Field::Id, Field::TypeAnnotation];
    }
    if matches!(holder, Node::TaggedTemplateExpression) {
        return &[Field::Tag, Field::Quasi];
    }
    if matches!(holder, Node::JSXOpeningElement) {
        return &[Field::Name, Field::Attributes];
    }
    if matches!(holder, Node::MetaProperty) {
        return &[Field::Meta, Field::Property];
    }
    &[]
}

impl<I, P> FieldHoldingService<I, P>
where
    I: Instruments,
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

    /// Holders whose child roles depend on child kind or grammar clauses (templates, imports, control flow).
    fn held_structured(
        &self,
        family: &ChildFamily<'_>,
        at: ChildIndex,
        holder: Node,
        child: Kind,
    ) -> FieldAssignment {
        let placing = &self.placing;
        if matches!(holder, Node::TemplateLiteral) {
            return FieldAssignment::Uniform(placing.by_kind(
                child,
                &[placing.kinded(Node::TemplateElement, Field::Quasis)],
                Field::Expressions,
            ));
        }
        if matches!(holder, Node::TSTemplateLiteralType) {
            return FieldAssignment::Uniform(placing.by_kind(
                child,
                &[placing.kinded(Node::TemplateElement, Field::Quasis)],
                Field::Types,
            ));
        }
        if matches!(holder, Node::SwitchStatement) {
            return FieldAssignment::Uniform(placing.by_kind(
                child,
                &[placing.kinded(Node::SwitchCase, Field::Cases)],
                Field::Discriminant,
            ));
        }
        if matches!(holder, Node::SwitchCase) {
            return FieldAssignment::Uniform(placing.by_clause(family, at, Field::Test));
        }
        if matches!(holder, Node::ImportDeclaration) {
            return FieldAssignment::Uniform(placing.by_kind(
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
            return FieldAssignment::Uniform(placing.by_kind(
                child,
                &[
                    placing.kinded(Node::ExportSpecifier, Field::Specifiers),
                    placing.kinded(Node::ImportAttribute, Field::Attributes),
                ],
                placing.by_clause(family, at, Field::Declaration),
            ));
        }
        if matches!(holder, Node::ExportAllDeclaration) {
            return FieldAssignment::Uniform(placing.by_kind(
                child,
                &[placing.kinded(Node::ImportAttribute, Field::Attributes)],
                placing.by_clause(family, at, Field::Exported),
            ));
        }
        self.held_clauses(family, at, holder, child)
    }

    /// Clauses, methods, and loop holders whose roles depend on lastness or clauses.
    fn held_clauses(
        &self,
        family: &ChildFamily<'_>,
        at: ChildIndex,
        holder: Node,
        child: Kind,
    ) -> FieldAssignment {
        let placing = &self.placing;
        if matches!(holder, Node::ExportSpecifier) {
            return FieldAssignment::Uniform(self.export_specifier(family, at));
        }
        if matches!(holder, Node::Property) {
            return FieldAssignment::Uniform(self.property(family, at, child));
        }
        if matches!(
            holder,
            Node::MethodDefinition | Node::TSAbstractMethodDefinition
        ) {
            return FieldAssignment::Uniform(match placing.place(family, at).lastness {
                Lastness::Last => Field::Value,
                Lastness::NotLast => Field::Key,
            });
        }
        if matches!(holder, Node::TSModuleDeclaration) {
            return FieldAssignment::Uniform(placing.by_kind(
                child,
                &[placing.kinded(Node::TSModuleBlock, Field::Body)],
                Field::Id,
            ));
        }
        if matches!(holder, Node::TSEnumDeclaration) {
            return FieldAssignment::Uniform(placing.by_kind(
                child,
                &[placing.kinded(Node::TSEnumBody, Field::Body)],
                Field::Id,
            ));
        }
        if matches!(holder, Node::CatchClause) {
            return FieldAssignment::Uniform(placing.by_kind(
                child,
                &[placing.kinded(Node::BlockStatement, Field::Body)],
                Field::Param,
            ));
        }
        if matches!(holder, Node::TryStatement) {
            return FieldAssignment::Uniform(placing.by_kind(
                child,
                &[placing.kinded(Node::CatchClause, Field::Handler)],
                placing.placed_nth(family, at, &[Field::Block, Field::Finalizer]),
            ));
        }
        if matches!(holder, Node::ForStatement) {
            return FieldAssignment::Uniform(placing.by_clause(family, at, Field::Init));
        }
        FieldAssignment::Contextual
    }

    /// Holders whose child roles depend on function/class/type/JSX clauses and child kinds.
    fn held_declarations(
        &self,
        family: &ChildFamily<'_>,
        at: ChildIndex,
        holder: Node,
        child: Kind,
    ) -> Field {
        let placing = &self.placing;
        if matches!(holder, Node::ArrowFunctionExpression) {
            return placing.by_clause(family, at, Field::Params);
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
                placing.by_clause(family, at, Field::Id),
            );
        }
        if matches!(holder, Node::TSMethodSignature) {
            return placing.by_clause(family, at, Field::Key);
        }
        if matches!(holder, Node::ClassDeclaration | Node::ClassExpression) {
            return placing.by_kind(
                child,
                &[
                    placing.kinded(Node::ClassBody, Field::Body),
                    placing.kinded(Node::TSClassImplements, Field::Implements),
                ],
                placing.by_clause(family, at, Field::Id),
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
                placing.by_clause(family, at, Field::Source),
            );
        }
        if matches!(holder, Node::TSMappedType) {
            return placing.by_clause(family, at, Field::Key);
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
    I: Instruments,
    P: FieldPlacingServicePort<Instruments = I>,
{
    type Instruments = I;

    fn positional(&self, holder: Node, at: Ordinal) -> Field {
        if let FieldAssignment::Uniform(role) = uniform_role(holder) {
            return role;
        }
        let roles = positional_roles(holder);
        if !roles.is_empty() {
            return self.placing.nth(roles, at);
        }
        Field::None
    }
    fn type_parameter(&self, family: &ChildFamily<'_>, at: ChildIndex) -> Field {
        let placing = &self.placing;
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(FieldHoldingService.type_parameter)
        )));
        let field = placing.by_clause(family, at, Field::Name);
        self.instruments.leave(mark, &[]);
        field
    }
    fn held(&self, family: &ChildFamily<'_>, at: ChildIndex, holder: Node, child: Kind) -> Field {
        if let FieldAssignment::Uniform(role) = uniform_role(holder) {
            return role;
        }
        let roles = positional_roles(holder);
        if !roles.is_empty() {
            return self.placing.placed_nth(family, at, roles);
        }
        if let FieldAssignment::Uniform(role) = self.held_structured(family, at, holder, child) {
            return role;
        }
        if matches!(holder, Node::TSTypeParameter) {
            return self.type_parameter(family, at);
        }
        self.held_declarations(family, at, holder, child)
    }
}
