//! Direct O(k) `ESTree` child enumeration entrypoints over plain `ChildCollector` buffers.

use super::super::types::{
    ChildCollector, DecoratorPlacement, FieldFilter, InterestFilter, InterestTable, MetaKind,
    OptionalKind, OxcKind, OxcNode,
};
use super::{child_emit, child_stmt, js_children, jsx_children, ts_decl_children};
use crate::domain::fields::types::Field;
use oxc_ast::AstKind;
use oxc_ast::ast::{BindingPattern, TSTypeAnnotation};
use oxc_span::GetSpan as _;
use ryo_language::walk::concepts::syntax_tree::schema::SiblingEdges;
use ryo_language::{FieldCode, Flag, Offset};

/// Convert a `BindingPattern` to its direct `AstKind`.
pub(in super::super) fn binding_kind<'ast>(pattern: &'ast BindingPattern<'ast>) -> AstKind<'ast> {
    child_stmt::binding_kind(pattern)
}

/// Push direct `ESTree` children of any `OxcNode` in O(k) source order with zero shadow tree.
pub(in super::super) fn push_children<'ast>(
    node: OxcNode<'ast>,
    len: Offset,
    out: &mut Vec<OxcNode<'ast>>,
) {
    let mut collector = ChildCollector {
        out,
        interest: InterestFilter::All,
        wanted: FieldFilter::All,
        parent_ctx: child_emit::parent_context_of(node),
        sib_edges: SiblingEdges::Both,
    };
    visit_children_collector(node, len, &mut collector);
}

/// Push direct `ESTree` children of `node` pruned inline by `table`.
pub(in super::super) fn push_children_with_interest<'ast>(
    node: OxcNode<'ast>,
    len: Offset,
    table: &InterestTable,
    out: &mut Vec<OxcNode<'ast>>,
) {
    let mut collector = ChildCollector {
        out,
        interest: InterestFilter::Table(table),
        wanted: FieldFilter::All,
        parent_ctx: child_emit::parent_context_of(node),
        sib_edges: SiblingEdges::Both,
    };
    visit_children_collector(node, len, &mut collector);
}

/// Push direct `ESTree` children of `node` matching `wanted`.
pub(in super::super) fn push_field_children<'ast>(
    node: OxcNode<'ast>,
    wanted: FieldCode,
    len: Offset,
    out: &mut Vec<OxcNode<'ast>>,
) {
    let mut collector = ChildCollector {
        out,
        interest: InterestFilter::All,
        wanted: FieldFilter::Only(wanted),
        parent_ctx: child_emit::parent_context_of(node),
        sib_edges: SiblingEdges::Both,
    };
    visit_children_collector(node, len, &mut collector);
}

/// Push children of block and control-flow statement productions.
#[inline]
fn try_push_stmt_ast<'ast>(
    kind: AstKind<'ast>,
    len: Offset,
    out: &mut ChildCollector<'_, 'ast>,
) -> Flag {
    if let AstKind::Program(it) = kind {
        child_stmt::push_body_stmts(out, &it.directives, &it.body, len);
        return Flag::Raised;
    }
    if let AstKind::Directive(it) = kind {
        child_emit::push_native(out, AstKind::StringLiteral(&it.expression), Field::Expression, len);
        return Flag::Raised;
    }
    if let AstKind::BlockStatement(it) = kind {
        child_stmt::push_body_stmts(out, &[], &it.body, len);
        return Flag::Raised;
    }
    if let AstKind::FunctionBody(it) = kind {
        child_stmt::push_body_stmts(out, &it.directives, &it.statements, len);
        return Flag::Raised;
    }
    if let AstKind::StaticBlock(it) = kind {
        child_stmt::push_body_stmts(out, &[], &it.body, len);
        return Flag::Raised;
    }
    if let AstKind::ExpressionStatement(it) = kind {
        child_emit::push_expr(out, &it.expression, Field::Expression, len);
        return Flag::Raised;
    }
    if let AstKind::IfStatement(it) = kind {
        child_emit::push_expr(out, &it.test, Field::Test, len);
        child_stmt::push_stmt(out, &it.consequent, Field::Consequent, len);
        if let Some(alt) = it.alternate.as_ref() {
            child_stmt::push_stmt(out, alt, Field::Alternate, len);
        }
        return Flag::Raised;
    }
    if let AstKind::DoWhileStatement(it) = kind {
        child_stmt::push_stmt(out, &it.body, Field::Body, len);
        child_emit::push_expr(out, &it.test, Field::Test, len);
        return Flag::Raised;
    }
    if let AstKind::WhileStatement(it) = kind {
        child_emit::push_expr(out, &it.test, Field::Test, len);
        child_stmt::push_stmt(out, &it.body, Field::Body, len);
        return Flag::Raised;
    }
    if let AstKind::ForStatement(it) = kind {
        js_children::push_for_stmt(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::ForInStatement(it) = kind {
        js_children::push_for_left(out, &it.left, len);
        child_emit::push_expr(out, &it.right, Field::Right, len);
        child_stmt::push_stmt(out, &it.body, Field::Body, len);
        return Flag::Raised;
    }
    if let AstKind::ForOfStatement(it) = kind {
        js_children::push_for_left(out, &it.left, len);
        child_emit::push_expr(out, &it.right, Field::Right, len);
        child_stmt::push_stmt(out, &it.body, Field::Body, len);
        return Flag::Raised;
    }
    if let AstKind::ContinueStatement(it) = kind {
        if let Some(label) = it.label.as_ref() {
            child_emit::push_native(out, AstKind::LabelIdentifier(label), Field::Label, len);
        }
        return Flag::Raised;
    }
    if let AstKind::BreakStatement(it) = kind {
        if let Some(label) = it.label.as_ref() {
            child_emit::push_native(out, AstKind::LabelIdentifier(label), Field::Label, len);
        }
        return Flag::Raised;
    }
    if let AstKind::ReturnStatement(it) = kind {
        if let Some(arg) = it.argument.as_ref() {
            child_emit::push_expr(out, arg, Field::Argument, len);
        }
        return Flag::Raised;
    }
    if let AstKind::WithStatement(it) = kind {
        child_emit::push_expr(out, &it.object, Field::Object, len);
        child_stmt::push_stmt(out, &it.body, Field::Body, len);
        return Flag::Raised;
    }
    if let AstKind::SwitchStatement(it) = kind {
        child_emit::push_expr(out, &it.discriminant, Field::Discriminant, len);
        jsx_children::push_switch_cases(out, &it.cases, len);
        return Flag::Raised;
    }
    if let AstKind::SwitchCase(it) = kind {
        jsx_children::push_switch_case(out, it, len);
        return Flag::Raised;
    }
    Flag::Lowered
}

/// Push children of exception, literal, template, member, and call expressions.
#[inline]
fn try_push_expr_primary_ast<'ast>(
    kind: AstKind<'ast>,
    len: Offset,
    out: &mut ChildCollector<'_, 'ast>,
) -> Flag {
    if let AstKind::LabeledStatement(it) = kind {
        child_emit::push_native(out, AstKind::LabelIdentifier(&it.label), Field::Label, len);
        child_stmt::push_stmt(out, &it.body, Field::Body, len);
        return Flag::Raised;
    }
    if let AstKind::ThrowStatement(it) = kind {
        child_emit::push_expr(out, &it.argument, Field::Argument, len);
        return Flag::Raised;
    }
    if let AstKind::TryStatement(it) = kind {
        child_emit::push_native(out, AstKind::BlockStatement(&it.block), Field::Block, len);
        if let Some(handler) = it.handler.as_deref() {
            child_emit::push_native(out, AstKind::CatchClause(handler), Field::Handler, len);
        }
        if let Some(finalizer) = it.finalizer.as_deref() {
            child_emit::push_native(out, AstKind::BlockStatement(finalizer), Field::Finalizer, len);
        }
        return Flag::Raised;
    }
    if let AstKind::CatchClause(it) = kind {
        js_children::push_catch_clause(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::ArrayExpression(it) = kind {
        js_children::push_array_expr(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::ObjectExpression(it) = kind {
        js_children::push_object_expr(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::ObjectProperty(it) = kind {
        js_children::push_object_prop(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::TemplateLiteral(it) = kind {
        js_children::push_template_lit(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::TaggedTemplateExpression(it) = kind {
        child_emit::push_expr(out, &it.tag, Field::Tag, len);
        if let Some(type_args) = it.type_arguments.as_deref() {
            child_emit::push_native(out, AstKind::TSTypeParameterInstantiation(type_args), Field::TypeArguments, len);
        }
        child_emit::push_native(out, AstKind::TemplateLiteral(&it.quasi), Field::Quasi, len);
        return Flag::Raised;
    }
    if let AstKind::ComputedMemberExpression(it) = kind {
        child_emit::push_expr(out, &it.object, Field::Object, len);
        child_emit::push_expr(out, &it.expression, Field::Property, len);
        return Flag::Raised;
    }
    if let AstKind::StaticMemberExpression(it) = kind {
        child_emit::push_expr(out, &it.object, Field::Object, len);
        child_emit::push_native(out, AstKind::IdentifierName(&it.property), Field::Property, len);
        return Flag::Raised;
    }
    if let AstKind::PrivateFieldExpression(it) = kind {
        child_emit::push_expr(out, &it.object, Field::Object, len);
        child_emit::push_native(out, AstKind::PrivateIdentifier(&it.field), Field::Property, len);
        return Flag::Raised;
    }
    if let AstKind::CallExpression(it) = kind {
        child_emit::push_expr(out, &it.callee, Field::Callee, len);
        if let Some(type_args) = it.type_arguments.as_deref() {
            child_emit::push_native(out, AstKind::TSTypeParameterInstantiation(type_args), Field::TypeArguments, len);
        }
        js_children::push_args(out, &it.arguments, len);
        return Flag::Raised;
    }
    if let AstKind::NewExpression(it) = kind {
        child_emit::push_expr(out, &it.callee, Field::Callee, len);
        if let Some(type_args) = it.type_arguments.as_deref() {
            child_emit::push_native(out, AstKind::TSTypeParameterInstantiation(type_args), Field::TypeArguments, len);
        }
        js_children::push_args(out, &it.arguments, len);
        return Flag::Raised;
    }
    Flag::Lowered
}

/// Push children of operator, async, arrow, and class-body expression/declaration productions.
#[inline]
fn try_push_expr_ops_ast<'ast>(
    kind: AstKind<'ast>,
    len: Offset,
    out: &mut ChildCollector<'_, 'ast>,
) -> Flag {
    if let AstKind::ImportMeta(it) = kind {
        child_emit::push_meta(out, it.span, MetaKind::ImportMeta);
        return Flag::Raised;
    }
    if let AstKind::NewTarget(it) = kind {
        child_emit::push_meta(out, it.span, MetaKind::NewTarget);
        return Flag::Raised;
    }
    if let AstKind::SpreadElement(it) = kind {
        child_emit::push_expr(out, &it.argument, Field::Argument, len);
        return Flag::Raised;
    }
    if let AstKind::UpdateExpression(it) = kind {
        child_stmt::push_simple_target(out, &it.argument, Field::Argument, len);
        return Flag::Raised;
    }
    if let AstKind::UnaryExpression(it) = kind {
        child_emit::push_expr(out, &it.argument, Field::Argument, len);
        return Flag::Raised;
    }
    if let AstKind::BinaryExpression(it) = kind {
        child_emit::push_expr(out, &it.left, Field::Left, len);
        child_emit::push_expr(out, &it.right, Field::Right, len);
        return Flag::Raised;
    }
    if let AstKind::PrivateInExpression(it) = kind {
        child_emit::push_native(out, AstKind::PrivateIdentifier(&it.left), Field::Left, len);
        child_emit::push_expr(out, &it.right, Field::Right, len);
        return Flag::Raised;
    }
    if let AstKind::LogicalExpression(it) = kind {
        child_emit::push_expr(out, &it.left, Field::Left, len);
        child_emit::push_expr(out, &it.right, Field::Right, len);
        return Flag::Raised;
    }
    if let AstKind::ConditionalExpression(it) = kind {
        child_emit::push_expr(out, &it.test, Field::Test, len);
        child_emit::push_expr(out, &it.consequent, Field::Consequent, len);
        child_emit::push_expr(out, &it.alternate, Field::Alternate, len);
        return Flag::Raised;
    }
    if let AstKind::AssignmentExpression(it) = kind {
        child_stmt::push_target(out, &it.left, Field::Left, len);
        child_emit::push_expr(out, &it.right, Field::Right, len);
        return Flag::Raised;
    }
    if let AstKind::SequenceExpression(it) = kind {
        js_children::push_expr_slice(out, &it.expressions, Field::Expressions, len);
        return Flag::Raised;
    }
    if let AstKind::AwaitExpression(it) = kind {
        child_emit::push_expr(out, &it.argument, Field::Argument, len);
        return Flag::Raised;
    }
    if let AstKind::YieldExpression(it) = kind {
        if let Some(arg) = it.argument.as_ref() {
            child_emit::push_expr(out, arg, Field::Argument, len);
        }
        return Flag::Raised;
    }
    if let AstKind::ChainExpression(it) = kind {
        js_children::push_chain_expr(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::ImportExpression(it) = kind {
        child_emit::push_expr(out, &it.source, Field::Source, len);
        if let Some(options) = it.options.as_ref() {
            child_emit::push_expr(out, options, Field::Options, len);
        }
        return Flag::Raised;
    }
    if let AstKind::ArrowFunctionExpression(it) = kind {
        js_children::push_arrow_fn(out, it, len);
        return Flag::Raised;
    }
    Flag::Lowered
}

/// Push children of variable, function, class, and ES module declarations.
#[inline]
fn try_push_decl_module_ast<'ast>(
    kind: AstKind<'ast>,
    len: Offset,
    out: &mut ChildCollector<'_, 'ast>,
) -> Flag {
    if let AstKind::VariableDeclaration(it) = kind {
        jsx_children::push_var_decl(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::VariableDeclarator(it) = kind {
        jsx_children::push_var_declarator(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::Function(it) = kind {
        js_children::push_function(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::Class(it) = kind {
        js_children::push_class(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::ClassBody(it) = kind {
        js_children::push_class_body(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::MethodDefinition(it) = kind {
        child_stmt::push_decorators(out, &it.decorators, len);
        child_emit::push_prop_key(out, &it.key, Field::Key, len);
        child_emit::push_native(out, AstKind::Function(&it.value), Field::Value, len);
        return Flag::Raised;
    }
    if let AstKind::PropertyDefinition(it) = kind {
        child_stmt::push_decorators(out, &it.decorators, len);
        child_emit::push_prop_key(out, &it.key, Field::Key, len);
        if let Some(ty) = it.type_annotation.as_deref() {
            child_emit::push_native(out, AstKind::TSTypeAnnotation(ty), Field::TypeAnnotation, len);
        }
        if let Some(value) = it.value.as_ref() {
            child_emit::push_expr(out, value, Field::Value, len);
        }
        return Flag::Raised;
    }
    if let AstKind::AccessorProperty(it) = kind {
        child_stmt::push_decorators(out, &it.decorators, len);
        child_emit::push_prop_key(out, &it.key, Field::Key, len);
        if let Some(ty) = it.type_annotation.as_deref() {
            child_emit::push_native(out, AstKind::TSTypeAnnotation(ty), Field::TypeAnnotation, len);
        }
        if let Some(value) = it.value.as_ref() {
            child_emit::push_expr(out, value, Field::Value, len);
        }
        return Flag::Raised;
    }
    if let AstKind::ImportDeclaration(it) = kind {
        js_children::push_import_decl(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::ImportSpecifier(it) = kind {
        child_stmt::push_export_name(out, &it.imported, Field::Imported, len);
        child_emit::push_native(out, AstKind::BindingIdentifier(&it.local), Field::Local, len);
        return Flag::Raised;
    }
    if let AstKind::ImportDefaultSpecifier(it) = kind {
        child_emit::push_native(out, AstKind::BindingIdentifier(&it.local), Field::Local, len);
        return Flag::Raised;
    }
    if let AstKind::ImportNamespaceSpecifier(it) = kind {
        child_emit::push_native(out, AstKind::BindingIdentifier(&it.local), Field::Local, len);
        return Flag::Raised;
    }
    if let AstKind::ImportAttribute(it) = kind {
        jsx_children::push_import_attr(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::ExportNamedDeclaration(it) = kind {
        js_children::push_export_named(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::ExportDefaultDeclaration(it) = kind {
        js_children::push_export_default(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::ExportAllDeclaration(it) = kind {
        if let Some(exported) = &it.exported {
            child_stmt::push_export_name(out, exported, Field::Exported, len);
        }
        child_emit::push_native(out, AstKind::StringLiteral(&it.source), Field::Source, len);
        if let Some(clause) = it.with_clause.as_deref() {
            child_stmt::push_with_clause(out, clause, len);
        }
        return Flag::Raised;
    }
    if let AstKind::ExportSpecifier(it) = kind {
        js_children::push_export_spec(out, it, len);
        return Flag::Raised;
    }
    Flag::Lowered
}

/// Push children of assignment targets, binding patterns, and JSX productions.
#[inline]
fn try_push_pattern_jsx_ast<'ast>(
    kind: AstKind<'ast>,
    len: Offset,
    out: &mut ChildCollector<'_, 'ast>,
) -> Flag {
    if let AstKind::ArrayAssignmentTarget(it) = kind {
        jsx_children::push_array_assign_target(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::ObjectAssignmentTarget(it) = kind {
        jsx_children::push_object_assign_target(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::AssignmentTargetRest(it) = kind {
        child_stmt::push_target(out, &it.target, Field::Argument, len);
        return Flag::Raised;
    }
    if let AstKind::AssignmentTargetWithDefault(it) = kind {
        child_stmt::push_target(out, &it.binding, Field::Left, len);
        child_emit::push_expr(out, &it.init, Field::Right, len);
        return Flag::Raised;
    }
    if let AstKind::AssignmentTargetPropertyIdentifier(it) = kind {
        jsx_children::push_assign_ident_prop(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::AssignmentTargetPropertyProperty(it) = kind {
        jsx_children::push_assign_prop(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::AssignmentPattern(it) = kind {
        child_emit::push_native(out, child_stmt::binding_kind(&it.left), Field::Left, len);
        child_emit::push_expr(out, &it.right, Field::Right, len);
        return Flag::Raised;
    }
    if let AstKind::ObjectPattern(it) = kind {
        jsx_children::push_object_pattern(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::BindingProperty(it) = kind {
        jsx_children::push_binding_prop(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::ArrayPattern(it) = kind {
        jsx_children::push_array_pattern(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::BindingRestElement(it) = kind {
        child_emit::push_native(out, child_stmt::binding_kind(&it.argument), Field::Argument, len);
        return Flag::Raised;
    }
    if let AstKind::JSXElement(it) = kind {
        jsx_children::push_jsx_element(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::JSXOpeningElement(it) = kind {
        jsx_children::push_jsx_opening(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::JSXClosingElement(it) = kind {
        jsx_children::push_jsx_name(out, &it.name, Field::Name, len);
        return Flag::Raised;
    }
    if let AstKind::JSXFragment(it) = kind {
        jsx_children::push_jsx_fragment(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::JSXNamespacedName(it) = kind {
        child_emit::push_jsx_ident(out, AstKind::JSXIdentifier(&it.namespace), Field::Namespace);
        child_emit::push_jsx_ident(out, AstKind::JSXIdentifier(&it.name), Field::Name);
        return Flag::Raised;
    }
    if let AstKind::JSXMemberExpression(it) = kind {
        jsx_children::push_jsx_member(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::JSXExpressionContainer(it) = kind {
        jsx_children::push_jsx_expr_container(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::JSXAttribute(it) = kind {
        jsx_children::push_jsx_attr(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::JSXSpreadAttribute(it) = kind {
        child_emit::push_expr(out, &it.argument, Field::Argument, len);
        return Flag::Raised;
    }
    if let AstKind::JSXSpreadChild(it) = kind {
        child_emit::push_expr(out, &it.expression, Field::Expression, len);
        return Flag::Raised;
    }
    Flag::Lowered
}

/// Dispatch direct child enumeration for a native `AstKind`.
fn push_ast_children<'ast>(
    kind: AstKind<'ast>,
    len: Offset,
    out: &mut ChildCollector<'_, 'ast>,
) {
    if try_push_stmt_ast(kind, len, out) == Flag::Raised {
        return;
    }
    if try_push_expr_primary_ast(kind, len, out) == Flag::Raised {
        return;
    }
    if try_push_expr_ops_ast(kind, len, out) == Flag::Raised {
        return;
    }
    if try_push_decl_module_ast(kind, len, out) == Flag::Raised {
        return;
    }
    if try_push_pattern_jsx_ast(kind, len, out) == Flag::Raised {
        return;
    }
    ts_decl_children::push_ts_decl_children(kind, len, out);
}

/// Push an optional `TSTypeAnnotation` node as `Field::TypeAnnotation`.
#[inline]
fn push_type_ann<'ast>(
    ty: &'ast TSTypeAnnotation<'ast>,
    len: Offset,
    out: &mut ChildCollector<'_, 'ast>,
) {
    child_emit::push_native(out, AstKind::TSTypeAnnotation(ty), Field::TypeAnnotation, len);
}

/// Enumerate direct children of `node` into `out`.
fn visit_children_collector<'ast>(
    node: OxcNode<'ast>,
    len: Offset,
    out: &mut ChildCollector<'_, 'ast>,
) {
    match node.kind {
        OxcKind::SyntheticIdentifier(_) => {}
        OxcKind::ParameterProperty(param) => {
            child_stmt::push_decorators(out, &param.decorators, len);
            child_stmt::push_param_inner(
                out,
                param,
                Field::Parameter,
                DecoratorPlacement::OnWrapper,
            );
        }
        OxcKind::ParameterDefault(param) => {
            if param.accessibility.is_none() && !param.readonly && !param.r#override {
                child_stmt::push_decorators(out, &param.decorators, len);
            }
            let annotated = if param.type_annotation.is_some() {
                OptionalKind::Present(OxcKind::AnnotatedParamBare(param))
            } else {
                OptionalKind::Absent
            };
            let end = param
                .type_annotation
                .as_ref()
                .map(|ty| ty.span.end)
                .or_else(|| param.optional.then_some(param.pattern.span().end + 1))
                .unwrap_or(0);
            child_stmt::push_binding(
                out,
                child_stmt::binding_kind(&param.pattern),
                annotated,
                end.into(),
                Field::Left,
            );
            if let Some(init) = param.initializer.as_deref() {
                child_emit::push_expr(out, init, Field::Right, len);
            }
        }
        OxcKind::AssignTargetDefault(prop) => {
            child_emit::push_native(
                out,
                AstKind::IdentifierReference(&prop.binding),
                Field::Left,
                len,
            );
            if let Some(init) = prop.init.as_ref() {
                child_emit::push_expr(out, init, Field::Right, len);
            }
        }
        OxcKind::AnnotatedParam(param) => {
            child_stmt::push_decorators(out, &param.decorators, len);
            push_ast_children(child_stmt::binding_kind(&param.pattern), len, out);
            if let Some(ty) = param.type_annotation.as_deref() {
                push_type_ann(ty, len, out);
            }
        }
        OxcKind::AnnotatedParamBare(param) => {
            push_ast_children(child_stmt::binding_kind(&param.pattern), len, out);
            if let Some(ty) = param.type_annotation.as_deref() {
                push_type_ann(ty, len, out);
            }
        }
        OxcKind::AnnotatedRest(rest) => {
            child_stmt::push_decorators(out, &rest.decorators, len);
            push_ast_children(AstKind::BindingRestElement(&rest.rest), len, out);
            if let Some(ty) = rest.type_annotation.as_deref() {
                push_type_ann(ty, len, out);
            }
        }
        OxcKind::AnnotatedCatch(param) => {
            push_ast_children(child_stmt::binding_kind(&param.pattern), len, out);
            if let Some(ty) = param.type_annotation.as_deref() {
                push_type_ann(ty, len, out);
            }
        }
        OxcKind::AnnotatedVarDecl(decl) => {
            push_ast_children(child_stmt::binding_kind(&decl.id), len, out);
            if let Some(ty) = decl.type_annotation.as_deref() {
                push_type_ann(ty, len, out);
            }
        }
        OxcKind::Native(kind) => {
            if node.leaf == Flag::Raised {
                return;
            }
            push_ast_children(kind, len, out);
        }
    }
}
