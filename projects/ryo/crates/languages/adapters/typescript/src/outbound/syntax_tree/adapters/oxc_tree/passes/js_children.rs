//! Direct O(k) `ESTree` child helpers for JS loops, functions, classes, and module declarations.

use super::super::types::{
    ChildCollector, ListIndex, ListLen, OptionalKind, OxcKind, ParentContext, PrevSibling,
};
use super::child_emit::NodeSink;
use super::{child_emit, child_stmt};
use crate::domain::fields::types::Field;
use core::cmp::Ordering;
use oxc_ast::ast::{
    Argument, ArrayExpression, ArrayExpressionElement, ArrowFunctionExpression, CatchClause,
    ChainElement, ChainExpression, Class, ClassBody, ClassElement, ExportDefaultDeclaration,
    ExportDefaultDeclarationKind, ExportNamedDeclaration, ExportSpecifier, Expression,
    ForStatement, ForStatementInit, ForStatementLeft, Function, ImportDeclaration,
    ImportDeclarationSpecifier, ObjectExpression, ObjectProperty, ObjectPropertyKind,
    TemplateLiteral,
};
use oxc_ast::{AstKind, match_expression, match_member_expression};
use oxc_span::GetSpan as _;
use ryo_language::walk::concepts::syntax_tree::schema::SiblingEdges;
use ryo_language::{Flag, Offset};

/// Push the left side of a `for-in` or `for-of` loop.
pub(super) fn push_for_left<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    left: &'ast ForStatementLeft<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    if let ForStatementLeft::VariableDeclaration(decl) = left {
        child_emit::push_native(out, AstKind::VariableDeclaration(decl), Field::Left, len);
    } else if let Some(target) = left.as_assignment_target() {
        child_stmt::push_target(out, target, Field::Left, len);
    } else {
        // Exhausted `ForStatementLeft` variants.
    }
}

/// Push children of a `ForStatement`.
pub(super) fn push_for_stmt<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    stmt: &'ast ForStatement<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    if let Some(init) = &stmt.init {
        match init {
            ForStatementInit::VariableDeclaration(decl) => {
                child_emit::push_native(out, AstKind::VariableDeclaration(decl), Field::Init, len);
            }
            match_expression!(ForStatementInit) => {
                child_emit::push_expr(out, init.to_expression(), Field::Init, len);
            }
        }
    }
    if let Some(test) = stmt.test.as_ref() {
        child_emit::push_expr(out, test, Field::Test, len);
    }
    if let Some(update) = stmt.update.as_ref() {
        child_emit::push_expr(out, update, Field::Update, len);
    }
    child_stmt::push_stmt(out, &stmt.body, Field::Body, len);
}

/// Push children of a `CatchClause`.
pub(super) fn push_catch_clause<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    clause: &'ast CatchClause<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    if let Some(param) = &clause.param {
        let annotated = if param.type_annotation.is_some() {
            OptionalKind::Present(OxcKind::AnnotatedCatch(param))
        } else {
            OptionalKind::Absent
        };
        let end = param.type_annotation.as_ref().map_or(0, |ty| ty.span.end);
        child_stmt::push_binding(
            out,
            child_stmt::binding_kind(&param.pattern),
            annotated,
            end.into(),
            Field::Param,
        );
    }
    child_emit::push_native(out, AstKind::BlockStatement(&clause.body), Field::Body, len);
}

/// Push children of an `ArrayExpression`.
pub(super) fn push_array_expr<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    arr: &'ast ArrayExpression<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    for elem in &arr.elements {
        match elem {
            ArrayExpressionElement::SpreadElement(spread) => {
                child_emit::push_native(out, AstKind::SpreadElement(spread), Field::Elements, len);
            }
            ArrayExpressionElement::Elision(_) => {}
            match_expression!(ArrayExpressionElement) => {
                child_emit::push_expr(out, elem.to_expression(), Field::Elements, len);
            }
        }
    }
}

/// Push children of an `ObjectExpression`.
pub(super) fn push_object_expr<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    obj: &'ast ObjectExpression<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    let total = ListLen(obj.properties.len());
    for (idx, prop) in obj.properties.iter().enumerate() {
        out.sib_edges = child_emit::list_sib_edges(ListIndex(idx), total, PrevSibling::None);
        match prop {
            ObjectPropertyKind::ObjectProperty(obj_prop) => {
                child_emit::push_native(
                    out,
                    AstKind::ObjectProperty(obj_prop),
                    Field::Properties,
                    len,
                );
            }
            ObjectPropertyKind::SpreadProperty(spread) => {
                child_emit::push_native(
                    out,
                    AstKind::SpreadElement(spread),
                    Field::Properties,
                    len,
                );
            }
        }
    }
    out.sib_edges = SiblingEdges::Both;
}

/// Push key/value pair in source order, marking shorthand value as a non-owning lexical alias.
pub(super) fn push_object_prop<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    prop: &'ast ObjectProperty<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    if prop.shorthand {
        child_emit::push_prop_key(out, &prop.key, Field::Key, len);
        let prev = out.parent_ctx;
        out.parent_ctx = ParentContext::ForceAlias;
        child_emit::push_expr(out, &prop.value, Field::Value, len);
        out.parent_ctx = prev;
    } else if child_emit::source_order(prop.value.span(), prop.key.span()) == Ordering::Less {
        child_emit::push_expr(out, &prop.value, Field::Value, len);
        child_emit::push_prop_key(out, &prop.key, Field::Key, len);
    } else {
        child_emit::push_prop_key(out, &prop.key, Field::Key, len);
        child_emit::push_expr(out, &prop.value, Field::Value, len);
    }
}

/// Push interleaved template quasis and expressions.
pub(super) fn push_template_lit<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    tpl: &'ast TemplateLiteral<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    let mut exprs = tpl.expressions.iter();
    for quasi in &tpl.quasis {
        child_emit::push_native(out, AstKind::TemplateElement(quasi), Field::Quasis, len);
        if let Some(expr) = exprs.next() {
            child_emit::push_expr(out, expr, Field::Expressions, len);
        }
    }
}

/// Push call or `new` expression arguments in `Field::Arguments`.
pub(super) fn push_args<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    args: &'ast [Argument<'ast>],
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    if child_emit::wants(out, Field::Arguments) == Flag::Raised {
        for arg in args {
            child_emit::push_arg(out, arg, Field::Arguments, len);
        }
    }
}

/// Push children of a `ChainExpression`.
pub(super) fn push_chain_expr<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    chain: &'ast ChainExpression<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    match &chain.expression {
        ChainElement::CallExpression(call) => {
            child_emit::push_native(out, AstKind::CallExpression(call), Field::Expression, len);
        }
        ChainElement::TSNonNullExpression(non_null) => {
            child_emit::push_native(
                out,
                AstKind::TSNonNullExpression(non_null),
                Field::Expression,
                len,
            );
        }
        match_member_expression!(ChainElement) => {
            child_stmt::push_member(
                out,
                chain.expression.to_member_expression(),
                Field::Expression,
                len,
            );
        }
    }
}

/// Push children of an `ArrowFunctionExpression`.
pub(super) fn push_arrow_fn<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    func: &'ast ArrowFunctionExpression<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    if let Some(params) = func.type_parameters.as_deref() {
        child_emit::push_native(
            out,
            AstKind::TSTypeParameterDeclaration(params),
            Field::TypeParameters,
            len,
        );
    }
    child_stmt::push_params(out, &func.params, Field::Params);
    if let Some(ret) = func.return_type.as_deref() {
        child_emit::push_native(out, AstKind::TSTypeAnnotation(ret), Field::ReturnType, len);
    }
    if let Some(expr) = func.get_expression() {
        child_emit::push_expr(out, expr, Field::Body, len);
    } else {
        child_emit::push_native(out, AstKind::FunctionBody(&func.body), Field::Body, len);
    }
}

/// Push children of a `Function`.
pub(super) fn push_function<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    func: &'ast Function<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    if let Some(id) = func.id.as_ref() {
        child_emit::push_native(out, AstKind::BindingIdentifier(id), Field::Id, len);
    }
    if let Some(params) = func.type_parameters.as_deref() {
        child_emit::push_native(
            out,
            AstKind::TSTypeParameterDeclaration(params),
            Field::TypeParameters,
            len,
        );
    }
    if let Some(this_param) = func.this_param.as_deref() {
        child_emit::push_native(
            out,
            AstKind::TSThisParameter(this_param),
            Field::Params,
            len,
        );
    }
    child_stmt::push_params(out, &func.params, Field::Params);
    if let Some(ret) = func.return_type.as_deref() {
        child_emit::push_native(out, AstKind::TSTypeAnnotation(ret), Field::ReturnType, len);
    }
    if let Some(body) = func.body.as_deref() {
        child_emit::push_native(out, AstKind::FunctionBody(body), Field::Body, len);
    }
}

/// Push children of a `Class`.
pub(super) fn push_class<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    class: &'ast Class<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    child_stmt::push_decorators(out, &class.decorators, len);
    if let Some(id) = class.id.as_ref() {
        child_emit::push_native(out, AstKind::BindingIdentifier(id), Field::Id, len);
    }
    if let Some(params) = class.type_parameters.as_deref() {
        child_emit::push_native(
            out,
            AstKind::TSTypeParameterDeclaration(params),
            Field::TypeParameters,
            len,
        );
    }
    if let Some(super_class) = class.super_class.as_ref() {
        child_emit::push_expr(out, super_class, Field::SuperClass, len);
    }
    if let Some(args) = class.super_type_arguments.as_deref() {
        child_emit::push_native(
            out,
            AstKind::TSTypeParameterInstantiation(args),
            Field::SuperTypeArguments,
            len,
        );
    }
    for imp in &class.implements {
        child_emit::push_native(out, AstKind::TSClassImplements(imp), Field::Implements, len);
    }
    child_emit::push_native(out, AstKind::ClassBody(&class.body), Field::Body, len);
}

/// Push children of a `ClassBody`.
pub(super) fn push_class_body<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    body: &'ast ClassBody<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    if child_emit::wants(out, Field::Body) == Flag::Lowered {
        return;
    }
    let total = ListLen(body.body.len());
    for (idx, elem) in body.body.iter().enumerate() {
        out.sib_edges = child_emit::list_sib_edges(ListIndex(idx), total, PrevSibling::None);
        let child = match elem {
            ClassElement::StaticBlock(item) => AstKind::StaticBlock(item),
            ClassElement::MethodDefinition(item) => AstKind::MethodDefinition(item),
            ClassElement::PropertyDefinition(item) => AstKind::PropertyDefinition(item),
            ClassElement::AccessorProperty(item) => AstKind::AccessorProperty(item),
            ClassElement::TSIndexSignature(item) => AstKind::TSIndexSignature(item),
        };
        child_emit::push_native(out, child, Field::Body, len);
    }
    out.sib_edges = SiblingEdges::Both;
}

/// Push children of an `ImportDeclaration`.
pub(super) fn push_import_decl<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    decl: &'ast ImportDeclaration<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    if let Some(specs) = &decl.specifiers {
        for spec in specs {
            let child = match spec {
                ImportDeclarationSpecifier::ImportSpecifier(item) => AstKind::ImportSpecifier(item),
                ImportDeclarationSpecifier::ImportDefaultSpecifier(item) => {
                    AstKind::ImportDefaultSpecifier(item)
                }
                ImportDeclarationSpecifier::ImportNamespaceSpecifier(item) => {
                    AstKind::ImportNamespaceSpecifier(item)
                }
            };
            child_emit::push_native(out, child, Field::Specifiers, len);
        }
    }
    child_emit::push_native(
        out,
        AstKind::StringLiteral(&decl.source),
        Field::Source,
        len,
    );
    if let Some(clause) = decl.with_clause.as_deref() {
        child_stmt::push_with_clause(out, clause, len);
    }
}

/// Push children of an `ExportDefaultDeclaration`.
pub(super) fn push_export_default<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    decl: &'ast ExportDefaultDeclaration<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    match &decl.declaration {
        ExportDefaultDeclarationKind::FunctionDeclaration(item) => {
            child_emit::push_native(out, AstKind::Function(item), Field::Declaration, len);
        }
        ExportDefaultDeclarationKind::ClassDeclaration(item) => {
            child_emit::push_native(out, AstKind::Class(item), Field::Declaration, len);
        }
        ExportDefaultDeclarationKind::TSInterfaceDeclaration(item) => {
            child_emit::push_native(
                out,
                AstKind::TSInterfaceDeclaration(item),
                Field::Declaration,
                len,
            );
        }
        match_expression!(ExportDefaultDeclarationKind) => {
            child_emit::push_expr(
                out,
                decl.declaration.to_expression(),
                Field::Declaration,
                len,
            );
        }
    }
}

/// Push children of an `ExportNamedDeclaration`.
pub(super) fn push_export_named<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    decl: &'ast ExportNamedDeclaration<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    if let Some(inner) = &decl.declaration {
        child_stmt::push_decl(out, inner, Field::Declaration, len);
    }
    for spec in &decl.specifiers {
        child_emit::push_native(out, AstKind::ExportSpecifier(spec), Field::Specifiers, len);
    }
    if let Some(source) = decl.source.as_ref() {
        child_emit::push_native(out, AstKind::StringLiteral(source), Field::Source, len);
    }
    if let Some(clause) = decl.with_clause.as_deref() {
        child_stmt::push_with_clause(out, clause, len);
    }
}

/// Push children of `ExportSpecifier` in source order, marking shorthand exported name as alias.
pub(super) fn push_export_spec<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    spec: &'ast ExportSpecifier<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    child_stmt::push_export_name(out, &spec.local, Field::Local, len);
    if spec.local.span() == spec.exported.span() {
        let prev = out.parent_ctx;
        out.parent_ctx = ParentContext::ForceAlias;
        child_stmt::push_export_name(out, &spec.exported, Field::Exported, len);
        out.parent_ctx = prev;
    } else {
        child_stmt::push_export_name(out, &spec.exported, Field::Exported, len);
    }
}

/// Push a slice of `Expression`s in one field.
pub(super) fn push_expr_slice<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    exprs: &'ast [Expression<'ast>],
    field: Field,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    for expr in exprs {
        child_emit::push_expr(out, expr, field, len);
    }
}
