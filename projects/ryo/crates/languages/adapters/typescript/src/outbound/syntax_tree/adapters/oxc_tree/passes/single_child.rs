//! Zero-allocation singleton child lookup for the hottest `ESTree` parent-field pairs.

use super::super::schemas;
use super::super::types::{DeferredFacts, LexicalContext, OptionalNode, OxcKind, OxcNode, TagBits};
use super::child_emit;
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use oxc_ast::ast::{
    AssignmentExpression, AssignmentTarget, BindingPattern, ChainElement, Expression, IfStatement,
    MemberExpression, PropertyKey, SimpleAssignmentTarget, Statement, TSTypeName, UpdateExpression,
};
use oxc_ast::{AstKind, match_expression, match_member_expression};
use oxc_span::Span;
use ryo_language::walk::concepts::syntax_tree::schema::{FieldChild, SiblingEdges};
use ryo_language::{FieldCode, Flag, Offset};

/// Build a singleton leaf `FieldChild::Single` guaranteed to have zero direct children.
#[inline]
pub(super) fn single_leaf_node(
    kind: AstKind<'_>,
    node: Node,
    field: FieldCode,
    span: Span,
) -> FieldChild<OxcNode<'_>> {
    FieldChild::Single(OxcNode {
        kind: OxcKind::Native(kind),
        node,
        field,
        span: schemas::byte_span(span),
        tag_raw: TagBits(u16::MAX),
        context: LexicalContext::Normal,
        leaf: Flag::Raised,
        sib_edges: SiblingEdges::Both,
        facts_state: DeferredFacts::Materialized,
    })
}

/// Build a singleton non-leaf `FieldChild::Single` that may own direct children.
#[inline]
pub(super) fn single_branch_node(
    kind: AstKind<'_>,
    node: Node,
    field: FieldCode,
    span: Span,
) -> FieldChild<OxcNode<'_>> {
    FieldChild::Single(OxcNode {
        kind: OxcKind::Native(kind),
        node,
        field,
        span: schemas::byte_span(span),
        tag_raw: TagBits(u16::MAX),
        context: LexicalContext::Normal,
        leaf: Flag::Lowered,
        sib_edges: SiblingEdges::Both,
        facts_state: DeferredFacts::Materialized,
    })
}

/// Resolve a single `Expression` child without allocating.
#[inline]
pub(super) fn expr_single_node<'ast>(
    expr: &'ast Expression<'ast>,
    field: Field,
    len: Offset,
) -> FieldChild<OxcNode<'ast>> {
    let inner = expr.without_parentheses();
    let fc = FieldCode::from(field);
    if let Expression::Identifier(id) = inner {
        single_leaf_node(
            AstKind::IdentifierReference(id),
            Node::Identifier,
            fc,
            id.span,
        )
    } else if let Expression::StringLiteral(lit) = inner {
        single_leaf_node(AstKind::StringLiteral(lit), Node::Literal, fc, lit.span)
    } else if let Expression::NumericLiteral(lit) = inner {
        single_leaf_node(AstKind::NumericLiteral(lit), Node::Literal, fc, lit.span)
    } else if let Expression::BooleanLiteral(lit) = inner {
        single_leaf_node(AstKind::BooleanLiteral(lit), Node::Literal, fc, lit.span)
    } else if let Expression::NullLiteral(lit) = inner {
        single_leaf_node(AstKind::NullLiteral(lit), Node::Literal, fc, lit.span)
    } else if let Expression::ThisExpression(this_expr) = inner {
        single_leaf_node(
            AstKind::ThisExpression(this_expr),
            Node::ThisExpression,
            fc,
            this_expr.span,
        )
    } else if let Expression::StaticMemberExpression(member) = inner {
        single_branch_node(
            AstKind::StaticMemberExpression(member),
            Node::MemberExpression,
            fc,
            member.span,
        )
    } else if let Expression::CallExpression(call) = inner {
        single_branch_node(
            AstKind::CallExpression(call),
            Node::CallExpression,
            fc,
            call.span,
        )
    } else if let Expression::ObjectExpression(obj) = inner {
        single_branch_node(
            AstKind::ObjectExpression(obj),
            Node::ObjectExpression,
            fc,
            obj.span,
        )
    } else if let Expression::ArrayExpression(arr) = inner {
        single_branch_node(
            AstKind::ArrayExpression(arr),
            Node::ArrayExpression,
            fc,
            arr.span,
        )
    } else if matches!(inner, Expression::V8IntrinsicExpression(_)) {
        FieldChild::Multiple
    } else {
        match child_emit::make_native(AstKind::from_expression(inner), field, len) {
            OptionalNode::Present(node) => FieldChild::Single(node),
            OptionalNode::Absent => FieldChild::Absent,
        }
    }
}

/// Resolve a single `PropertyKey` child without allocating.
#[inline]
fn prop_key_single_node<'ast>(
    key: &'ast PropertyKey<'ast>,
    field: Field,
    len: Offset,
) -> FieldChild<OxcNode<'ast>> {
    let fc = FieldCode::from(field);
    match key {
        PropertyKey::StaticIdentifier(ident) => single_leaf_node(
            AstKind::IdentifierName(ident),
            Node::Identifier,
            fc,
            ident.span,
        ),
        PropertyKey::PrivateIdentifier(ident) => single_leaf_node(
            AstKind::PrivateIdentifier(ident),
            Node::PrivateIdentifier,
            fc,
            ident.span,
        ),
        match_expression!(PropertyKey) => expr_single_node(key.to_expression(), field, len),
    }
}

/// Resolve a singleton child for an `AssignmentExpression`.
#[inline]
fn assign_single_child<'ast>(
    assign: &'ast AssignmentExpression<'ast>,
    wanted: FieldCode,
    len: Offset,
) -> FieldChild<OxcNode<'ast>> {
    if wanted == FieldCode::from(Field::Right) {
        return expr_single_node(&assign.right, Field::Right, len);
    }
    if wanted != FieldCode::from(Field::Left) {
        return FieldChild::Absent;
    }
    if let AssignmentTarget::AssignmentTargetIdentifier(id) = &assign.left {
        single_leaf_node(
            AstKind::IdentifierReference(id),
            Node::Identifier,
            wanted,
            id.span,
        )
    } else if let AssignmentTarget::StaticMemberExpression(member) = &assign.left {
        single_branch_node(
            AstKind::StaticMemberExpression(member),
            Node::MemberExpression,
            wanted,
            member.span,
        )
    } else if let AssignmentTarget::ComputedMemberExpression(member) = &assign.left {
        single_branch_node(
            AstKind::ComputedMemberExpression(member),
            Node::MemberExpression,
            wanted,
            member.span,
        )
    } else if let AssignmentTarget::PrivateFieldExpression(member) = &assign.left {
        single_branch_node(
            AstKind::PrivateFieldExpression(member),
            Node::MemberExpression,
            wanted,
            member.span,
        )
    } else {
        FieldChild::Multiple
    }
}

/// Resolve a singleton child for a `ChainExpression`.
#[inline]
fn chain_single_child<'ast>(
    elem: &'ast ChainElement<'ast>,
    wanted: FieldCode,
    len: Offset,
) -> FieldChild<OxcNode<'ast>> {
    match elem {
        ChainElement::CallExpression(call) => single_branch_node(
            AstKind::CallExpression(call),
            Node::CallExpression,
            wanted,
            call.span,
        ),
        ChainElement::StaticMemberExpression(member) => single_branch_node(
            AstKind::StaticMemberExpression(member),
            Node::MemberExpression,
            wanted,
            member.span,
        ),
        ChainElement::ComputedMemberExpression(member) => single_branch_node(
            AstKind::ComputedMemberExpression(member),
            Node::MemberExpression,
            wanted,
            member.span,
        ),
        ChainElement::PrivateFieldExpression(member) => single_branch_node(
            AstKind::PrivateFieldExpression(member),
            Node::MemberExpression,
            wanted,
            member.span,
        ),
        ChainElement::TSNonNullExpression(expr) => {
            match child_emit::make_native(
                AstKind::TSNonNullExpression(expr),
                Field::Expression,
                len,
            ) {
                OptionalNode::Present(node) => FieldChild::Single(node),
                OptionalNode::Absent => FieldChild::Absent,
            }
        }
    }
}

/// Resolve a singleton child for an `IfStatement`.
#[inline]
fn if_stmt_single_child<'ast>(
    stmt: &'ast IfStatement<'ast>,
    wanted: FieldCode,
    len: Offset,
) -> FieldChild<OxcNode<'ast>> {
    if wanted == FieldCode::from(Field::Test) {
        return expr_single_node(&stmt.test, Field::Test, len);
    }
    if wanted != FieldCode::from(Field::Alternate) {
        return FieldChild::Multiple;
    }
    let Some(alt) = stmt.alternate.as_ref() else {
        return FieldChild::Absent;
    };
    if let Statement::BlockStatement(block) = alt {
        match child_emit::make_native(AstKind::BlockStatement(block), Field::Alternate, len) {
            OptionalNode::Present(node) => FieldChild::Single(node),
            OptionalNode::Absent => FieldChild::Multiple,
        }
    } else if let Statement::IfStatement(nested) = alt {
        match child_emit::make_native(AstKind::IfStatement(nested), Field::Alternate, len) {
            OptionalNode::Present(node) => FieldChild::Single(node),
            OptionalNode::Absent => FieldChild::Multiple,
        }
    } else {
        FieldChild::Multiple
    }
}

/// Resolve a singleton child for an `UpdateExpression`.
#[inline]
fn update_single_child<'ast>(
    update: &'ast UpdateExpression<'ast>,
    wanted: FieldCode,
    len: Offset,
) -> FieldChild<OxcNode<'ast>> {
    if wanted != FieldCode::from(Field::Argument) {
        return FieldChild::Absent;
    }
    let arg_kind = match &update.argument {
        SimpleAssignmentTarget::AssignmentTargetIdentifier(id) => AstKind::IdentifierReference(id),
        SimpleAssignmentTarget::TSAsExpression(expr) => AstKind::TSAsExpression(expr),
        SimpleAssignmentTarget::TSSatisfiesExpression(expr) => AstKind::TSSatisfiesExpression(expr),
        SimpleAssignmentTarget::TSNonNullExpression(expr) => AstKind::TSNonNullExpression(expr),
        SimpleAssignmentTarget::TSTypeAssertion(expr) => AstKind::TSTypeAssertion(expr),
        match_member_expression!(SimpleAssignmentTarget) => {
            match update.argument.to_member_expression() {
                MemberExpression::ComputedMemberExpression(comp) => {
                    AstKind::ComputedMemberExpression(comp)
                }
                MemberExpression::StaticMemberExpression(stat) => {
                    AstKind::StaticMemberExpression(stat)
                }
                MemberExpression::PrivateFieldExpression(priv_field) => {
                    AstKind::PrivateFieldExpression(priv_field)
                }
            }
        }
    };
    match child_emit::make_native(arg_kind, Field::Argument, len) {
        OptionalNode::Present(emitted) => FieldChild::Single(emitted),
        OptionalNode::Absent => FieldChild::Absent,
    }
}

/// Outcome of attempting a singleton-child fast path on a subset of AST kinds.
enum SingleLookup<'ast> {
    /// AST kind was handled by this group.
    Handled(FieldChild<OxcNode<'ast>>),
    /// AST kind belongs to a different group.
    Unhandled,
}

/// Fast singleton lookup for call and member-expression nodes.
fn single_call_or_member_field(
    kind: AstKind<'_>,
    wanted: FieldCode,
    len: Offset,
) -> SingleLookup<'_> {
    if let AstKind::CallExpression(call) = kind {
        SingleLookup::Handled(if wanted == FieldCode::from(Field::Callee) {
            expr_single_node(&call.callee, Field::Callee, len)
        } else if wanted == FieldCode::from(Field::Arguments) && call.arguments.is_empty() {
            FieldChild::Absent
        } else {
            FieldChild::Multiple
        })
    } else if let AstKind::NewExpression(expr) = kind {
        SingleLookup::Handled(if wanted == FieldCode::from(Field::Callee) {
            expr_single_node(&expr.callee, Field::Callee, len)
        } else if wanted == FieldCode::from(Field::Arguments) && expr.arguments.is_empty() {
            FieldChild::Absent
        } else {
            FieldChild::Multiple
        })
    } else if let AstKind::StaticMemberExpression(member) = kind {
        SingleLookup::Handled(if wanted == FieldCode::from(Field::Property) {
            single_leaf_node(
                AstKind::IdentifierName(&member.property),
                Node::Identifier,
                wanted,
                member.property.span,
            )
        } else if wanted == FieldCode::from(Field::Object) {
            expr_single_node(&member.object, Field::Object, len)
        } else {
            FieldChild::Absent
        })
    } else if let AstKind::ComputedMemberExpression(member) = kind {
        SingleLookup::Handled(if wanted == FieldCode::from(Field::Property) {
            expr_single_node(&member.expression, Field::Property, len)
        } else if wanted == FieldCode::from(Field::Object) {
            expr_single_node(&member.object, Field::Object, len)
        } else {
            FieldChild::Absent
        })
    } else if let AstKind::PrivateFieldExpression(member) = kind {
        SingleLookup::Handled(if wanted == FieldCode::from(Field::Property) {
            single_leaf_node(
                AstKind::PrivateIdentifier(&member.field),
                Node::PrivateIdentifier,
                wanted,
                member.field.span,
            )
        } else if wanted == FieldCode::from(Field::Object) {
            expr_single_node(&member.object, Field::Object, len)
        } else {
            FieldChild::Absent
        })
    } else {
        SingleLookup::Unhandled
    }
}

/// Fast singleton lookup for operator and expression nodes.
fn single_expr_field(kind: AstKind<'_>, wanted: FieldCode, len: Offset) -> SingleLookup<'_> {
    if let AstKind::BinaryExpression(bin) = kind {
        SingleLookup::Handled(if wanted == FieldCode::from(Field::Left) {
            expr_single_node(&bin.left, Field::Left, len)
        } else if wanted == FieldCode::from(Field::Right) {
            expr_single_node(&bin.right, Field::Right, len)
        } else {
            FieldChild::Absent
        })
    } else if let AstKind::LogicalExpression(logic) = kind {
        SingleLookup::Handled(if wanted == FieldCode::from(Field::Left) {
            expr_single_node(&logic.left, Field::Left, len)
        } else if wanted == FieldCode::from(Field::Right) {
            expr_single_node(&logic.right, Field::Right, len)
        } else {
            FieldChild::Absent
        })
    } else if let AstKind::AssignmentExpression(assign) = kind {
        SingleLookup::Handled(assign_single_child(assign, wanted, len))
    } else if let AstKind::UnaryExpression(unary) = kind
        && wanted == FieldCode::from(Field::Argument)
    {
        SingleLookup::Handled(expr_single_node(&unary.argument, Field::Argument, len))
    } else if let AstKind::UpdateExpression(update) = kind {
        SingleLookup::Handled(update_single_child(update, wanted, len))
    } else if let AstKind::ChainExpression(chain) = kind
        && wanted == FieldCode::from(Field::Expression)
    {
        SingleLookup::Handled(chain_single_child(&chain.expression, wanted, len))
    } else if let AstKind::ConditionalExpression(cond) = kind {
        SingleLookup::Handled(if wanted == FieldCode::from(Field::Test) {
            expr_single_node(&cond.test, Field::Test, len)
        } else if wanted == FieldCode::from(Field::Consequent) {
            expr_single_node(&cond.consequent, Field::Consequent, len)
        } else if wanted == FieldCode::from(Field::Alternate) {
            expr_single_node(&cond.alternate, Field::Alternate, len)
        } else {
            FieldChild::Absent
        })
    } else {
        SingleLookup::Unhandled
    }
}

/// Fast singleton lookup for statements and control-flow nodes.
fn single_stmt_field(kind: AstKind<'_>, wanted: FieldCode, len: Offset) -> SingleLookup<'_> {
    if let AstKind::ExpressionStatement(stmt) = kind
        && wanted == FieldCode::from(Field::Expression)
    {
        SingleLookup::Handled(expr_single_node(&stmt.expression, Field::Expression, len))
    } else if let AstKind::ReturnStatement(stmt) = kind
        && wanted == FieldCode::from(Field::Argument)
    {
        SingleLookup::Handled(match &stmt.argument {
            Some(arg) => expr_single_node(arg, Field::Argument, len),
            None => FieldChild::Absent,
        })
    } else if let AstKind::ThrowStatement(stmt) = kind
        && wanted == FieldCode::from(Field::Argument)
    {
        SingleLookup::Handled(expr_single_node(&stmt.argument, Field::Argument, len))
    } else if let AstKind::AwaitExpression(expr) = kind
        && wanted == FieldCode::from(Field::Argument)
    {
        SingleLookup::Handled(expr_single_node(&expr.argument, Field::Argument, len))
    } else if let AstKind::IfStatement(stmt) = kind {
        SingleLookup::Handled(if_stmt_single_child(stmt, wanted, len))
    } else if let AstKind::WhileStatement(stmt) = kind
        && wanted == FieldCode::from(Field::Test)
    {
        SingleLookup::Handled(expr_single_node(&stmt.test, Field::Test, len))
    } else if let AstKind::DoWhileStatement(stmt) = kind
        && wanted == FieldCode::from(Field::Test)
    {
        SingleLookup::Handled(expr_single_node(&stmt.test, Field::Test, len))
    } else if let AstKind::ForStatement(stmt) = kind
        && wanted == FieldCode::from(Field::Test)
    {
        SingleLookup::Handled(match &stmt.test {
            Some(test) => expr_single_node(test, Field::Test, len),
            None => FieldChild::Absent,
        })
    } else {
        SingleLookup::Unhandled
    }
}

/// Fast singleton lookup for TS heritage and import specifier nodes.
fn single_import_or_ts_field(
    kind: AstKind<'_>,
    wanted: FieldCode,
    len: Offset,
) -> SingleLookup<'_> {
    if let AstKind::TSTypeReference(ty_ref) = kind
        && wanted == FieldCode::from(Field::TypeName)
        && let TSTypeName::IdentifierReference(id) = &ty_ref.type_name
    {
        return SingleLookup::Handled(single_leaf_node(
            AstKind::IdentifierReference(id),
            Node::Identifier,
            wanted,
            id.span,
        ));
    }
    if let AstKind::TSInterfaceHeritage(heritage) = kind
        && wanted == FieldCode::from(Field::Expression)
    {
        return SingleLookup::Handled(expr_single_node(
            &heritage.expression,
            Field::Expression,
            len,
        ));
    }
    if let AstKind::TSClassImplements(impls) = kind
        && wanted == FieldCode::from(Field::Expression)
        && let TSTypeName::IdentifierReference(id) = &impls.expression
    {
        return SingleLookup::Handled(single_leaf_node(
            AstKind::IdentifierReference(id),
            Node::Identifier,
            wanted,
            id.span,
        ));
    }
    if let AstKind::ImportSpecifier(spec) = kind
        && wanted == FieldCode::from(Field::Local)
    {
        return SingleLookup::Handled(single_leaf_node(
            AstKind::BindingIdentifier(&spec.local),
            Node::Identifier,
            wanted,
            spec.local.span,
        ));
    }
    if let AstKind::ImportDefaultSpecifier(spec) = kind
        && wanted == FieldCode::from(Field::Local)
    {
        return SingleLookup::Handled(single_leaf_node(
            AstKind::BindingIdentifier(&spec.local),
            Node::Identifier,
            wanted,
            spec.local.span,
        ));
    }
    if let AstKind::ImportNamespaceSpecifier(spec) = kind
        && wanted == FieldCode::from(Field::Local)
    {
        return SingleLookup::Handled(single_leaf_node(
            AstKind::BindingIdentifier(&spec.local),
            Node::Identifier,
            wanted,
            spec.local.span,
        ));
    }
    SingleLookup::Unhandled
}

/// Fast singleton lookup for declarations, classes, properties, and empty lists.
fn single_decl_field(kind: AstKind<'_>, wanted: FieldCode, len: Offset) -> FieldChild<OxcNode<'_>> {
    if let AstKind::VariableDeclarator(decl) = kind {
        return if wanted == FieldCode::from(Field::Init) {
            match &decl.init {
                Some(init) => expr_single_node(init, Field::Init, len),
                None => FieldChild::Absent,
            }
        } else if wanted == FieldCode::from(Field::Id)
            && decl.type_annotation.is_none()
            && let BindingPattern::BindingIdentifier(id) = &decl.id
        {
            single_leaf_node(
                AstKind::BindingIdentifier(id),
                Node::Identifier,
                wanted,
                id.span,
            )
        } else {
            FieldChild::Multiple
        };
    }
    if let AstKind::Class(class) = kind
        && wanted == FieldCode::from(Field::SuperClass)
    {
        return match &class.super_class {
            Some(super_cls) => expr_single_node(super_cls, Field::SuperClass, len),
            None => FieldChild::Absent,
        };
    }
    if let AstKind::ObjectProperty(prop) = kind {
        return if wanted == FieldCode::from(Field::Key) {
            prop_key_single_node(&prop.key, Field::Key, len)
        } else if wanted == FieldCode::from(Field::Value) {
            match expr_single_node(&prop.value, Field::Value, len) {
                FieldChild::Single(mut child) => {
                    if prop.shorthand {
                        child.context = LexicalContext::Alias;
                    }
                    FieldChild::Single(child)
                }
                FieldChild::Absent => FieldChild::Absent,
                FieldChild::Multiple => FieldChild::Multiple,
            }
        } else {
            FieldChild::Absent
        };
    }
    if let AstKind::MethodDefinition(method) = kind {
        return if wanted == FieldCode::from(Field::Key) {
            prop_key_single_node(&method.key, Field::Key, len)
        } else if wanted == FieldCode::from(Field::Value) {
            match child_emit::make_native(AstKind::Function(&method.value), Field::Value, len) {
                OptionalNode::Present(emitted) => FieldChild::Single(emitted),
                OptionalNode::Absent => FieldChild::Multiple,
            }
        } else {
            FieldChild::Multiple
        };
    }
    if let AstKind::Function(func) = kind
        && wanted == FieldCode::from(Field::Params)
        && func.params.items.is_empty()
        && func.params.rest.is_none()
        && func.this_param.is_none()
    {
        return FieldChild::Absent;
    }
    if let AstKind::ArrowFunctionExpression(arrow) = kind
        && wanted == FieldCode::from(Field::Params)
        && arrow.params.items.is_empty()
        && arrow.params.rest.is_none()
    {
        return FieldChild::Absent;
    }
    if let AstKind::ArrayExpression(arr) = kind
        && wanted == FieldCode::from(Field::Elements)
        && arr.elements.is_empty()
    {
        return FieldChild::Absent;
    }
    FieldChild::Multiple
}

/// Resolve a singleton direct child production occupying `wanted` without allocating a buffer.
pub(in super::super) fn single_field_child(
    node: OxcNode<'_>,
    wanted: FieldCode,
    len: Offset,
) -> FieldChild<OxcNode<'_>> {
    if node.leaf == Flag::Raised {
        return FieldChild::Absent;
    }
    if node.context != LexicalContext::Normal {
        return FieldChild::Multiple;
    }
    let OxcKind::Native(kind) = node.kind else {
        return FieldChild::Multiple;
    };
    if let SingleLookup::Handled(result) = single_call_or_member_field(kind, wanted, len) {
        return result;
    }
    if let SingleLookup::Handled(result) = single_expr_field(kind, wanted, len) {
        return result;
    }
    if let SingleLookup::Handled(result) = single_stmt_field(kind, wanted, len) {
        return result;
    }
    if let SingleLookup::Handled(result) = single_import_or_ts_field(kind, wanted, len) {
        return result;
    }
    single_decl_field(kind, wanted, len)
}
