//! Direct O(k) `ESTree` child helpers for JSX, switch clauses, variables, and destructuring patterns.

use super::super::schemas;
use super::super::types::{
    ChildCollector, DeferredFacts, LexicalContext, ListIndex, ListLen, OptionalKind, OxcKind,
    OxcNode, ParentContext, PrevSibling, TagBits,
};
use super::child_emit::NodeSink;
use super::{child_emit, child_stmt};
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use core::cmp::Ordering;
use oxc_ast::ast::{
    ArrayAssignmentTarget, ArrayPattern, AssignmentTargetProperty,
    AssignmentTargetPropertyIdentifier, AssignmentTargetPropertyProperty, BindingProperty,
    ImportAttribute, ImportAttributeKey, JSXAttribute, JSXAttributeItem, JSXAttributeName,
    JSXAttributeValue, JSXChild, JSXElement, JSXElementName, JSXExpression, JSXExpressionContainer,
    JSXFragment, JSXMemberExpression, JSXMemberExpressionObject, JSXOpeningElement,
    ObjectAssignmentTarget, ObjectPattern, SwitchCase, VariableDeclaration, VariableDeclarator,
};
use oxc_ast::{AstKind, match_expression};
use oxc_span::GetSpan as _;
use ryo_language::walk::concepts::syntax_tree::schema::SiblingEdges;
use ryo_language::{FieldCode, Flag, Offset};

/// Push a `JSXElementName` child.
pub(super) fn push_jsx_name<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    name: &'ast JSXElementName<'ast>,
    field: Field,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    match name {
        JSXElementName::Identifier(item) => {
            child_emit::push_jsx_ident(out, AstKind::JSXIdentifier(item), field);
        }
        JSXElementName::IdentifierReference(item) => {
            child_emit::push_jsx_ident(out, AstKind::IdentifierReference(item), field);
        }
        JSXElementName::NamespacedName(item) => {
            child_emit::push_native(out, AstKind::JSXNamespacedName(item), field, len);
        }
        JSXElementName::MemberExpression(item) => {
            child_emit::push_native(out, AstKind::JSXMemberExpression(item), field, len);
        }
        JSXElementName::ThisExpression(item) => {
            child_emit::push_native(out, AstKind::ThisExpression(item), field, len);
        }
    }
}

/// Convert a `JSXChild` into its direct `AstKind`.
fn jsx_child_kind<'ast>(child: &'ast JSXChild<'ast>) -> AstKind<'ast> {
    match child {
        JSXChild::Text(item) => AstKind::JSXText(item),
        JSXChild::Element(item) => AstKind::JSXElement(item),
        JSXChild::Fragment(item) => AstKind::JSXFragment(item),
        JSXChild::ExpressionContainer(item) => AstKind::JSXExpressionContainer(item),
        JSXChild::Spread(item) => AstKind::JSXSpreadChild(item),
    }
}

/// Push `ESTree` children of shorthand destructuring `({ x } = obj)` or `({ x = 1 } = obj)`.
pub(super) fn push_assign_ident_prop<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    prop: &'ast AssignmentTargetPropertyIdentifier<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    child_emit::push_item(
        out,
        OxcNode {
            kind: OxcKind::SyntheticIdentifier(prop.binding.span),
            node: Node::Identifier,
            field: FieldCode::from(Field::Key),
            span: schemas::byte_span(prop.binding.span),
            tag_raw: TagBits(u16::MAX),
            context: LexicalContext::Alias,
            leaf: Flag::Raised,
            sib_edges: SiblingEdges::Both,
            facts_state: DeferredFacts::Materialized,
        },
    );
    if prop.init.is_some() {
        child_emit::push_item(
            out,
            OxcNode {
                kind: OxcKind::AssignTargetDefault(prop),
                node: Node::AssignmentPattern,
                field: FieldCode::from(Field::Value),
                span: schemas::byte_span(prop.span),
                tag_raw: TagBits(u16::MAX),
                context: LexicalContext::Normal,
                leaf: Flag::Lowered,
                sib_edges: SiblingEdges::Both,
                facts_state: DeferredFacts::Materialized,
            },
        );
    } else {
        child_emit::push_native(
            out,
            AstKind::IdentifierReference(&prop.binding),
            Field::Value,
            len,
        );
    }
}

/// Push children of an `ObjectAssignmentTarget`.
pub(super) fn push_object_assign_target<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    obj: &'ast ObjectAssignmentTarget<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    for prop in &obj.properties {
        match prop {
            AssignmentTargetProperty::AssignmentTargetPropertyIdentifier(item) => {
                child_emit::push_native(
                    out,
                    AstKind::AssignmentTargetPropertyIdentifier(item),
                    Field::Properties,
                    len,
                );
            }
            AssignmentTargetProperty::AssignmentTargetPropertyProperty(item) => {
                child_emit::push_native(
                    out,
                    AstKind::AssignmentTargetPropertyProperty(item),
                    Field::Properties,
                    len,
                );
            }
        }
    }
    if let Some(rest) = obj.rest.as_deref() {
        child_emit::push_native(
            out,
            AstKind::AssignmentTargetRest(rest),
            Field::Properties,
            len,
        );
    }
}

/// Push children of a `JSXOpeningElement`.
pub(super) fn push_jsx_opening<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    open: &'ast JSXOpeningElement<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    push_jsx_name(out, &open.name, Field::Name, len);
    if let Some(args) = open.type_arguments.as_deref() {
        child_emit::push_native(
            out,
            AstKind::TSTypeParameterInstantiation(args),
            Field::TypeArguments,
            len,
        );
    }
    for attr in &open.attributes {
        match attr {
            JSXAttributeItem::Attribute(item) => {
                child_emit::push_native(out, AstKind::JSXAttribute(item), Field::Attributes, len);
            }
            JSXAttributeItem::SpreadAttribute(item) => {
                child_emit::push_native(
                    out,
                    AstKind::JSXSpreadAttribute(item),
                    Field::Attributes,
                    len,
                );
            }
        }
    }
}

/// Push children of a `JSXAttribute`.
pub(super) fn push_jsx_attr<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    attr: &'ast JSXAttribute<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    match &attr.name {
        JSXAttributeName::Identifier(ident) => {
            child_emit::push_jsx_ident(out, AstKind::JSXIdentifier(ident), Field::Name);
        }
        JSXAttributeName::NamespacedName(ns) => {
            child_emit::push_native(out, AstKind::JSXNamespacedName(ns), Field::Name, len);
        }
    }
    if let Some(val) = &attr.value {
        let child = match val {
            JSXAttributeValue::StringLiteral(item) => AstKind::StringLiteral(item),
            JSXAttributeValue::ExpressionContainer(item) => AstKind::JSXExpressionContainer(item),
            JSXAttributeValue::Element(item) => AstKind::JSXElement(item),
            JSXAttributeValue::Fragment(item) => AstKind::JSXFragment(item),
        };
        child_emit::push_native(out, child, Field::Value, len);
    }
}

/// Push children of a `JSXMemberExpression`.
pub(super) fn push_jsx_member<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    expr: &'ast JSXMemberExpression<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    match &expr.object {
        JSXMemberExpressionObject::IdentifierReference(ident) => {
            child_emit::push_jsx_ident(out, AstKind::IdentifierReference(ident), Field::Object);
        }
        JSXMemberExpressionObject::MemberExpression(member) => {
            child_emit::push_native(
                out,
                AstKind::JSXMemberExpression(member),
                Field::Object,
                len,
            );
        }
        JSXMemberExpressionObject::ThisExpression(this_e) => {
            child_emit::push_native(out, AstKind::ThisExpression(this_e), Field::Object, len);
        }
    }
    child_emit::push_jsx_ident(out, AstKind::JSXIdentifier(&expr.property), Field::Property);
}

/// Push children of a `SwitchCase`.
pub(super) fn push_switch_case<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    case: &'ast SwitchCase<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    if let Some(test) = case.test.as_ref() {
        child_emit::push_expr(out, test, Field::Test, len);
    }
    let total = ListLen(case.consequent.len());
    let prev = if case.test.is_some() {
        PrevSibling::Present
    } else {
        PrevSibling::None
    };
    for (idx, stmt) in case.consequent.iter().enumerate() {
        out.sib_edges = child_emit::list_sib_edges(ListIndex(idx), total, prev);
        child_stmt::push_stmt(out, stmt, Field::Consequent, len);
    }
    out.sib_edges = SiblingEdges::Both;
}

/// Push a slice of `SwitchCase`s.
pub(super) fn push_switch_cases<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    branches: &'ast [SwitchCase<'ast>],
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    for branch in branches {
        child_emit::push_native(out, AstKind::SwitchCase(branch), Field::Cases, len);
    }
}

/// Push children of a `VariableDeclaration`.
pub(super) fn push_var_decl<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    decl: &'ast VariableDeclaration<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    for item in &decl.declarations {
        child_emit::push_native(
            out,
            AstKind::VariableDeclarator(item),
            Field::Declarations,
            len,
        );
    }
}

/// Push children of a `VariableDeclarator`.
pub(super) fn push_var_declarator<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    decl: &'ast VariableDeclarator<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    let annotated = if decl.type_annotation.is_some() {
        OptionalKind::Present(OxcKind::AnnotatedVarDecl(decl))
    } else {
        OptionalKind::Absent
    };
    let end = decl.type_annotation.as_ref().map_or(0, |ty| ty.span.end);
    child_stmt::push_binding(
        out,
        child_stmt::binding_kind(&decl.id),
        annotated,
        end.into(),
        Field::Id,
    );
    if let Some(init) = decl.init.as_ref() {
        child_emit::push_expr(out, init, Field::Init, len);
    }
}

/// Push children of an `ImportAttribute`.
pub(super) fn push_import_attr<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    attr: &'ast ImportAttribute<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    let key = match &attr.key {
        ImportAttributeKey::Identifier(ident) => AstKind::IdentifierName(ident),
        ImportAttributeKey::StringLiteral(lit) => AstKind::StringLiteral(lit),
    };
    child_emit::push_native(out, key, Field::Key, len);
    child_emit::push_native(out, AstKind::StringLiteral(&attr.value), Field::Value, len);
}

/// Push children of an `ArrayAssignmentTarget`.
pub(super) fn push_array_assign_target<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    arr: &'ast ArrayAssignmentTarget<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    for elem in arr.elements.iter().flatten() {
        child_stmt::push_target_default(out, elem, Field::Elements, len);
    }
    if let Some(rest) = arr.rest.as_deref() {
        child_emit::push_native(
            out,
            AstKind::AssignmentTargetRest(rest),
            Field::Elements,
            len,
        );
    }
}

/// Push children of an `AssignmentTargetPropertyProperty`.
pub(super) fn push_assign_prop<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    prop: &'ast AssignmentTargetPropertyProperty<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    if child_emit::source_order(prop.binding.span(), prop.name.span()) == Ordering::Less {
        child_stmt::push_target_default(out, &prop.binding, Field::Value, len);
        child_emit::push_prop_key(out, &prop.name, Field::Key, len);
    } else {
        child_emit::push_prop_key(out, &prop.name, Field::Key, len);
        child_stmt::push_target_default(out, &prop.binding, Field::Value, len);
    }
}

/// Push children of a `BindingProperty`, marking shorthand key as a non-owning lexical alias.
pub(super) fn push_binding_prop<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    prop: &'ast BindingProperty<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    if prop.shorthand {
        let prev = out.parent_ctx;
        out.parent_ctx = ParentContext::ForceAlias;
        child_emit::push_prop_key(out, &prop.key, Field::Key, len);
        out.parent_ctx = prev;
        child_emit::push_native(
            out,
            child_stmt::binding_kind(&prop.value),
            Field::Value,
            len,
        );
    } else if child_emit::source_order(prop.value.span(), prop.key.span()) == Ordering::Less {
        child_emit::push_native(
            out,
            child_stmt::binding_kind(&prop.value),
            Field::Value,
            len,
        );
        child_emit::push_prop_key(out, &prop.key, Field::Key, len);
    } else {
        child_emit::push_prop_key(out, &prop.key, Field::Key, len);
        child_emit::push_native(
            out,
            child_stmt::binding_kind(&prop.value),
            Field::Value,
            len,
        );
    }
}

/// Push children of an `ObjectPattern`.
pub(super) fn push_object_pattern<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    obj: &'ast ObjectPattern<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    for prop in &obj.properties {
        child_emit::push_native(out, AstKind::BindingProperty(prop), Field::Properties, len);
    }
    if let Some(rest) = obj.rest.as_deref() {
        child_emit::push_native(
            out,
            AstKind::BindingRestElement(rest),
            Field::Properties,
            len,
        );
    }
}

/// Push children of an `ArrayPattern`.
pub(super) fn push_array_pattern<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    arr: &'ast ArrayPattern<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    for elem in arr.elements.iter().flatten() {
        child_emit::push_native(out, child_stmt::binding_kind(elem), Field::Elements, len);
    }
    if let Some(rest) = arr.rest.as_deref() {
        child_emit::push_native(out, AstKind::BindingRestElement(rest), Field::Elements, len);
    }
}

/// Push children of a `JSXElement`.
pub(super) fn push_jsx_element<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    elem: &'ast JSXElement<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    child_emit::push_native(
        out,
        AstKind::JSXOpeningElement(&elem.opening_element),
        Field::OpeningElement,
        len,
    );
    for child in &elem.children {
        child_emit::push_native(out, jsx_child_kind(child), Field::Children, len);
    }
    if let Some(closing) = elem.closing_element.as_deref() {
        child_emit::push_native(
            out,
            AstKind::JSXClosingElement(closing),
            Field::ClosingElement,
            len,
        );
    }
}

/// Push children of a `JSXFragment`.
pub(super) fn push_jsx_fragment<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    frag: &'ast JSXFragment<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    child_emit::push_native(
        out,
        AstKind::JSXOpeningFragment(&frag.opening_fragment),
        Field::OpeningFragment,
        len,
    );
    for child in &frag.children {
        child_emit::push_native(out, jsx_child_kind(child), Field::Children, len);
    }
    child_emit::push_native(
        out,
        AstKind::JSXClosingFragment(&frag.closing_fragment),
        Field::ClosingFragment,
        len,
    );
}

/// Push children of a `JSXExpressionContainer`.
pub(super) fn push_jsx_expr_container<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    container: &'ast JSXExpressionContainer<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    match &container.expression {
        JSXExpression::EmptyExpression(empty) => {
            child_emit::push_native(
                out,
                AstKind::JSXEmptyExpression(empty),
                Field::Expression,
                len,
            );
        }
        match_expression!(JSXExpression) => {
            child_emit::push_expr(
                out,
                container.expression.to_expression(),
                Field::Expression,
                len,
            );
        }
    }
}

/// Dispatch destructuring-pattern and JSX `AstKind` children; returns `Flag::Raised` if handled.
pub(super) fn push_pattern_and_jsx_ast_children<'ast, S>(
    kind: AstKind<'ast>,
    len: Offset,
    out: &mut ChildCollector<'_, S>,
) -> Flag
where
    S: NodeSink<'ast>,
{
    if let AstKind::ArrayAssignmentTarget(it) = kind {
        push_array_assign_target(out, it, len);
    } else if let AstKind::ObjectAssignmentTarget(it) = kind {
        push_object_assign_target(out, it, len);
    } else if let AstKind::AssignmentTargetRest(it) = kind {
        child_stmt::push_target(out, &it.target, Field::Argument, len);
    } else if let AstKind::AssignmentTargetWithDefault(it) = kind {
        child_stmt::push_target(out, &it.binding, Field::Left, len);
        child_emit::push_expr(out, &it.init, Field::Right, len);
    } else if let AstKind::AssignmentTargetPropertyIdentifier(it) = kind {
        push_assign_ident_prop(out, it, len);
    } else if let AstKind::AssignmentTargetPropertyProperty(it) = kind {
        push_assign_prop(out, it, len);
    } else if let AstKind::AssignmentPattern(it) = kind {
        child_emit::push_native(out, child_stmt::binding_kind(&it.left), Field::Left, len);
        child_emit::push_expr(out, &it.right, Field::Right, len);
    } else if let AstKind::ObjectPattern(it) = kind {
        push_object_pattern(out, it, len);
    } else if let AstKind::BindingProperty(it) = kind {
        push_binding_prop(out, it, len);
    } else if let AstKind::ArrayPattern(it) = kind {
        push_array_pattern(out, it, len);
    } else if let AstKind::BindingRestElement(it) = kind {
        child_emit::push_native(
            out,
            child_stmt::binding_kind(&it.argument),
            Field::Argument,
            len,
        );
    } else if let AstKind::JSXElement(it) = kind {
        push_jsx_element(out, it, len);
    } else if let AstKind::JSXOpeningElement(it) = kind {
        push_jsx_opening(out, it, len);
    } else if let AstKind::JSXClosingElement(it) = kind {
        push_jsx_name(out, &it.name, Field::Name, len);
    } else if let AstKind::JSXFragment(it) = kind {
        push_jsx_fragment(out, it, len);
    } else if let AstKind::JSXNamespacedName(it) = kind {
        child_emit::push_jsx_ident(out, AstKind::JSXIdentifier(&it.namespace), Field::Namespace);
        child_emit::push_jsx_ident(out, AstKind::JSXIdentifier(&it.name), Field::Name);
    } else if let AstKind::JSXMemberExpression(it) = kind {
        push_jsx_member(out, it, len);
    } else if let AstKind::JSXExpressionContainer(it) = kind {
        push_jsx_expr_container(out, it, len);
    } else if let AstKind::JSXAttribute(it) = kind {
        push_jsx_attr(out, it, len);
    } else if let AstKind::JSXSpreadAttribute(it) = kind {
        child_emit::push_expr(out, &it.argument, Field::Argument, len);
    } else if let AstKind::JSXSpreadChild(it) = kind {
        child_emit::push_expr(out, &it.expression, Field::Expression, len);
    } else {
        return Flag::Lowered;
    }
    Flag::Raised
}
