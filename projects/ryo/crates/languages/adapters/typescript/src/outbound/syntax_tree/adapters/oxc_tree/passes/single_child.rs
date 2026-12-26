//! Zero-allocation singleton child lookup for the hottest `ESTree` parent-field pairs.

use super::super::schemas;
use super::super::types::{LexicalContext, OptionalNode, OxcKind, OxcNode, TagBits};
use super::child_emit;
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use oxc_ast::ast::{
    AssignmentExpression, AssignmentTarget, BindingPattern, ChainElement, Expression, IfStatement,
    PropertyKey, Statement, TSTypeName,
};
use oxc_ast::{AstKind, match_expression};
use oxc_span::Span;
use ryo_language::walk::concepts::syntax_tree::schema::{FieldChild, SiblingEdges};
use ryo_language::{FieldCode, Flag, Offset};

/// Build a singleton `FieldChild::Single` with standard defaults.
#[inline]
fn single_node(
    kind: AstKind<'_>,
    node: Node,
    field: FieldCode,
    span: Span,
    leaf: Flag,
) -> FieldChild<OxcNode<'_>> {
    FieldChild::Single(OxcNode {
        kind: OxcKind::Native(kind),
        node,
        field,
        span: schemas::byte_span(span),
        tag_raw: TagBits(u16::MAX),
        context: LexicalContext::Normal,
        leaf,
        sib_edges: SiblingEdges::Both,
    })
}

/// Resolve a single `Expression` child without allocating.
#[inline]
fn expr_single_node<'ast>(
    expr: &'ast Expression<'ast>,
    field: Field,
    len: Offset,
) -> FieldChild<OxcNode<'ast>> {
    let inner = expr.without_parentheses();
    let fc = FieldCode::from(field);
    if let Expression::Identifier(id) = inner {
        return single_node(AstKind::IdentifierReference(id), Node::Identifier, fc, id.span, Flag::Raised);
    }
    if let Expression::StringLiteral(lit) = inner {
        return single_node(AstKind::StringLiteral(lit), Node::Literal, fc, lit.span, Flag::Raised);
    }
    if let Expression::NumericLiteral(lit) = inner {
        return single_node(AstKind::NumericLiteral(lit), Node::Literal, fc, lit.span, Flag::Raised);
    }
    if let Expression::BooleanLiteral(lit) = inner {
        return single_node(AstKind::BooleanLiteral(lit), Node::Literal, fc, lit.span, Flag::Raised);
    }
    if let Expression::NullLiteral(lit) = inner {
        return single_node(AstKind::NullLiteral(lit), Node::Literal, fc, lit.span, Flag::Raised);
    }
    if let Expression::ThisExpression(this_expr) = inner {
        return single_node(AstKind::ThisExpression(this_expr), Node::ThisExpression, fc, this_expr.span, Flag::Raised);
    }
    if let Expression::StaticMemberExpression(member) = inner {
        return single_node(AstKind::StaticMemberExpression(member), Node::MemberExpression, fc, member.span, Flag::Lowered);
    }
    if let Expression::CallExpression(call) = inner {
        return single_node(AstKind::CallExpression(call), Node::CallExpression, fc, call.span, Flag::Lowered);
    }
    if let Expression::ObjectExpression(obj) = inner {
        return single_node(AstKind::ObjectExpression(obj), Node::ObjectExpression, fc, obj.span, Flag::Lowered);
    }
    if let Expression::ArrayExpression(arr) = inner {
        return single_node(AstKind::ArrayExpression(arr), Node::ArrayExpression, fc, arr.span, Flag::Lowered);
    }
    if let Expression::V8IntrinsicExpression(_) = inner {
        return FieldChild::Multiple;
    }
    match child_emit::make_native(AstKind::from_expression(inner), field, len) {
        OptionalNode::Present(node) => FieldChild::Single(node),
        OptionalNode::Absent => FieldChild::Absent,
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
        PropertyKey::StaticIdentifier(ident) => single_node(
            AstKind::IdentifierName(ident),
            Node::Identifier,
            fc,
            ident.span,
            Flag::Raised,
        ),
        PropertyKey::PrivateIdentifier(ident) => single_node(
            AstKind::PrivateIdentifier(ident),
            Node::PrivateIdentifier,
            fc,
            ident.span,
            Flag::Raised,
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
        return single_node(AstKind::IdentifierReference(id), Node::Identifier, wanted, id.span, Flag::Raised);
    }
    if let AssignmentTarget::StaticMemberExpression(member) = &assign.left {
        return single_node(AstKind::StaticMemberExpression(member), Node::MemberExpression, wanted, member.span, Flag::Lowered);
    }
    if let AssignmentTarget::ComputedMemberExpression(member) = &assign.left {
        return single_node(AstKind::ComputedMemberExpression(member), Node::MemberExpression, wanted, member.span, Flag::Lowered);
    }
    if let AssignmentTarget::PrivateFieldExpression(member) = &assign.left {
        return single_node(AstKind::PrivateFieldExpression(member), Node::MemberExpression, wanted, member.span, Flag::Lowered);
    }
    FieldChild::Multiple
}

/// Resolve a singleton child for a `ChainExpression`.
#[inline]
fn chain_single_child<'ast>(
    elem: &'ast ChainElement<'ast>,
    wanted: FieldCode,
    len: Offset,
) -> FieldChild<OxcNode<'ast>> {
    match elem {
        ChainElement::CallExpression(call) => single_node(
            AstKind::CallExpression(call),
            Node::CallExpression,
            wanted,
            call.span,
            Flag::Lowered,
        ),
        ChainElement::StaticMemberExpression(member) => single_node(
            AstKind::StaticMemberExpression(member),
            Node::MemberExpression,
            wanted,
            member.span,
            Flag::Lowered,
        ),
        ChainElement::ComputedMemberExpression(member) => single_node(
            AstKind::ComputedMemberExpression(member),
            Node::MemberExpression,
            wanted,
            member.span,
            Flag::Lowered,
        ),
        ChainElement::PrivateFieldExpression(member) => single_node(
            AstKind::PrivateFieldExpression(member),
            Node::MemberExpression,
            wanted,
            member.span,
            Flag::Lowered,
        ),
        ChainElement::TSNonNullExpression(expr) => {
            match child_emit::make_native(AstKind::TSNonNullExpression(expr), Field::Expression, len)
            {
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
        return match child_emit::make_native(AstKind::BlockStatement(block), Field::Alternate, len)
        {
            OptionalNode::Present(node) => FieldChild::Single(node),
            OptionalNode::Absent => FieldChild::Multiple,
        };
    }
    if let Statement::IfStatement(nested) = alt {
        return match child_emit::make_native(AstKind::IfStatement(nested), Field::Alternate, len) {
            OptionalNode::Present(node) => FieldChild::Single(node),
            OptionalNode::Absent => FieldChild::Multiple,
        };
    }
    FieldChild::Multiple
}

/// Resolve singleton children for call, member, binary, logical, and assignment expressions.
#[inline]
fn expr_ops_single_child(
    kind: AstKind<'_>,
    wanted: FieldCode,
    len: Offset,
) -> FieldChild<OxcNode<'_>> {
    if let AstKind::CallExpression(call) = kind {
        if wanted == FieldCode::from(Field::Callee) {
            return expr_single_node(&call.callee, Field::Callee, len);
        }
        if wanted == FieldCode::from(Field::Arguments) && call.arguments.is_empty() {
            return FieldChild::Absent;
        }
        return FieldChild::Multiple;
    }
    if let AstKind::NewExpression(expr) = kind {
        if wanted == FieldCode::from(Field::Callee) {
            return expr_single_node(&expr.callee, Field::Callee, len);
        }
        if wanted == FieldCode::from(Field::Arguments) && expr.arguments.is_empty() {
            return FieldChild::Absent;
        }
        return FieldChild::Multiple;
    }
    if let AstKind::StaticMemberExpression(member) = kind {
        if wanted == FieldCode::from(Field::Property) {
            return single_node(AstKind::IdentifierName(&member.property), Node::Identifier, wanted, member.property.span, Flag::Raised);
        }
        if wanted == FieldCode::from(Field::Object) {
            return expr_single_node(&member.object, Field::Object, len);
        }
        return FieldChild::Absent;
    }
    if let AstKind::ComputedMemberExpression(member) = kind {
        if wanted == FieldCode::from(Field::Property) {
            return expr_single_node(&member.expression, Field::Property, len);
        }
        if wanted == FieldCode::from(Field::Object) {
            return expr_single_node(&member.object, Field::Object, len);
        }
        return FieldChild::Absent;
    }
    if let AstKind::PrivateFieldExpression(member) = kind {
        if wanted == FieldCode::from(Field::Property) {
            return single_node(AstKind::PrivateIdentifier(&member.field), Node::PrivateIdentifier, wanted, member.field.span, Flag::Raised);
        }
        if wanted == FieldCode::from(Field::Object) {
            return expr_single_node(&member.object, Field::Object, len);
        }
        return FieldChild::Absent;
    }
    if let AstKind::BinaryExpression(bin) = kind {
        if wanted == FieldCode::from(Field::Left) {
            return expr_single_node(&bin.left, Field::Left, len);
        }
        if wanted == FieldCode::from(Field::Right) {
            return expr_single_node(&bin.right, Field::Right, len);
        }
        return FieldChild::Absent;
    }
    if let AstKind::LogicalExpression(logic) = kind {
        if wanted == FieldCode::from(Field::Left) {
            return expr_single_node(&logic.left, Field::Left, len);
        }
        if wanted == FieldCode::from(Field::Right) {
            return expr_single_node(&logic.right, Field::Right, len);
        }
        return FieldChild::Absent;
    }
    if let AstKind::AssignmentExpression(assign) = kind {
        return assign_single_child(assign, wanted, len);
    }
    FieldChild::Multiple
}

/// Resolve singleton children for remaining expressions and statements.
#[inline]
fn stmt_expr_single_child(
    kind: AstKind<'_>,
    wanted: FieldCode,
    len: Offset,
) -> FieldChild<OxcNode<'_>> {
    if let AstKind::UnaryExpression(unary) = kind
        && wanted == FieldCode::from(Field::Argument)
    {
        return expr_single_node(&unary.argument, Field::Argument, len);
    }
    if let AstKind::ChainExpression(chain) = kind
        && wanted == FieldCode::from(Field::Expression)
    {
        return chain_single_child(&chain.expression, wanted, len);
    }
    if let AstKind::ExpressionStatement(stmt) = kind
        && wanted == FieldCode::from(Field::Expression)
    {
        return expr_single_node(&stmt.expression, Field::Expression, len);
    }
    if let AstKind::ReturnStatement(stmt) = kind
        && wanted == FieldCode::from(Field::Argument)
    {
        return match &stmt.argument {
            Some(arg) => expr_single_node(arg, Field::Argument, len),
            None => FieldChild::Absent,
        };
    }
    if let AstKind::ThrowStatement(stmt) = kind
        && wanted == FieldCode::from(Field::Argument)
    {
        return expr_single_node(&stmt.argument, Field::Argument, len);
    }
    if let AstKind::AwaitExpression(expr) = kind
        && wanted == FieldCode::from(Field::Argument)
    {
        return expr_single_node(&expr.argument, Field::Argument, len);
    }
    if let AstKind::IfStatement(stmt) = kind {
        return if_stmt_single_child(stmt, wanted, len);
    }
    if let AstKind::WhileStatement(stmt) = kind
        && wanted == FieldCode::from(Field::Test)
    {
        return expr_single_node(&stmt.test, Field::Test, len);
    }
    if let AstKind::DoWhileStatement(stmt) = kind
        && wanted == FieldCode::from(Field::Test)
    {
        return expr_single_node(&stmt.test, Field::Test, len);
    }
    if let AstKind::ForStatement(stmt) = kind
        && wanted == FieldCode::from(Field::Test)
    {
        return match &stmt.test {
            Some(test) => expr_single_node(test, Field::Test, len),
            None => FieldChild::Absent,
        };
    }
    if let AstKind::ConditionalExpression(cond) = kind {
        if wanted == FieldCode::from(Field::Test) {
            return expr_single_node(&cond.test, Field::Test, len);
        }
        if wanted == FieldCode::from(Field::Consequent) {
            return expr_single_node(&cond.consequent, Field::Consequent, len);
        }
        if wanted == FieldCode::from(Field::Alternate) {
            return expr_single_node(&cond.alternate, Field::Alternate, len);
        }
        return FieldChild::Absent;
    }
    FieldChild::Multiple
}

/// Resolve singleton children for declarations, properties, imports, and TS references.
#[inline]
fn decl_prop_single_child(
    kind: AstKind<'_>,
    wanted: FieldCode,
    len: Offset,
) -> FieldChild<OxcNode<'_>> {
    if let AstKind::TSTypeReference(ty_ref) = kind
        && wanted == FieldCode::from(Field::TypeName)
        && let TSTypeName::IdentifierReference(id) = &ty_ref.type_name
    {
        return single_node(AstKind::IdentifierReference(id), Node::Identifier, wanted, id.span, Flag::Raised);
    }
    if let AstKind::TSInterfaceHeritage(heritage) = kind
        && wanted == FieldCode::from(Field::Expression)
    {
        return expr_single_node(&heritage.expression, Field::Expression, len);
    }
    if let AstKind::TSClassImplements(impls) = kind
        && wanted == FieldCode::from(Field::Expression)
        && let TSTypeName::IdentifierReference(id) = &impls.expression
    {
        return single_node(AstKind::IdentifierReference(id), Node::Identifier, wanted, id.span, Flag::Raised);
    }
    if let AstKind::ImportSpecifier(spec) = kind
        && wanted == FieldCode::from(Field::Local)
    {
        return single_node(AstKind::BindingIdentifier(&spec.local), Node::Identifier, wanted, spec.local.span, Flag::Raised);
    }
    if let AstKind::ImportDefaultSpecifier(spec) = kind
        && wanted == FieldCode::from(Field::Local)
    {
        return single_node(AstKind::BindingIdentifier(&spec.local), Node::Identifier, wanted, spec.local.span, Flag::Raised);
    }
    if let AstKind::ImportNamespaceSpecifier(spec) = kind
        && wanted == FieldCode::from(Field::Local)
    {
        return single_node(AstKind::BindingIdentifier(&spec.local), Node::Identifier, wanted, spec.local.span, Flag::Raised);
    }
    if let AstKind::VariableDeclarator(decl) = kind {
        if wanted == FieldCode::from(Field::Init) {
            return match &decl.init {
                Some(init) => expr_single_node(init, Field::Init, len),
                None => FieldChild::Absent,
            };
        }
        if wanted == FieldCode::from(Field::Id)
            && decl.type_annotation.is_none()
            && let BindingPattern::BindingIdentifier(id) = &decl.id
        {
            return single_node(AstKind::BindingIdentifier(id), Node::Identifier, wanted, id.span, Flag::Raised);
        }
        return FieldChild::Multiple;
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
        if wanted == FieldCode::from(Field::Key) {
            return prop_key_single_node(&prop.key, Field::Key, len);
        }
        if wanted == FieldCode::from(Field::Value) {
            return expr_single_node(&prop.value, Field::Value, len);
        }
        return FieldChild::Absent;
    }
    if let AstKind::MethodDefinition(method) = kind {
        if wanted == FieldCode::from(Field::Key) {
            return prop_key_single_node(&method.key, Field::Key, len);
        }
        if wanted == FieldCode::from(Field::Value) {
            return match child_emit::make_native(AstKind::Function(&method.value), Field::Value, len)
            {
                OptionalNode::Present(node) => FieldChild::Single(node),
                OptionalNode::Absent => FieldChild::Multiple,
            };
        }
        return FieldChild::Multiple;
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
    let ops = expr_ops_single_child(kind, wanted, len);
    if !matches!(ops, FieldChild::Multiple) {
        return ops;
    }
    let stmts = stmt_expr_single_child(kind, wanted, len);
    if !matches!(stmts, FieldChild::Multiple) {
        return stmts;
    }
    decl_prop_single_child(kind, wanted, len)
}
