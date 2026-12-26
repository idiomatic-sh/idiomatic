//! Exhaustive zero-alloc direct child enumeration for `ruff_tree`.

use super::super::schemas;
use super::super::types::{ChildFilter, ParentNode, PyNode, StringContext};
use super::children_expr;
use crate::domain::labels::types::Field;
use ruff_python_ast::{AnyNodeRef, ArgOrKeyword, NodeKind as RuffNode};
use ryo_language::{FieldCode, Flag};

/// Append direct child productions of `parent` in exact source order with ASDL field roles.
pub(in super::super) fn push_children<'ast>(parent: PyNode<'ast>, out: &mut Vec<PyNode<'ast>>) {
    push_children_direct(parent, ChildFilter::All, out);
}

/// Append direct child productions of `parent` matching `wanted` in exact source order.
pub(in super::super) fn push_field_children<'ast>(
    parent: PyNode<'ast>,
    wanted: FieldCode,
    out: &mut Vec<PyNode<'ast>>,
) {
    push_children_direct(parent, ChildFilter::Only(wanted), out);
}

/// Exhaustive zero-alloc direct child enumeration over every `AnyNodeRef` variant.
pub(in super::super) fn push_children_direct<'ast>(
    parent: PyNode<'ast>,
    filter: ChildFilter,
    out: &mut Vec<PyNode<'ast>>,
) {
    if schemas::is_leaf(parent.ast) == Flag::Raised {
        return;
    }
    let strings = if parent.ast.kind() == RuffNode::ExprFString {
        StringContext::Formatted
    } else if parent.ast.kind() == RuffNode::ExprTString {
        StringContext::Template
    } else {
        parent.strings
    };
    if parent.ast.is_statement() {
        push_def_and_assign_children(parent.ast, strings, filter, out);
        push_control_and_import_children(parent.ast, strings, filter, out);
        return;
    }
    if parent.ast.is_expression() {
        children_expr::push_expr_children(parent.ast, strings, filter, out);
        return;
    }
    push_def_and_assign_children(parent.ast, strings, filter, out);
    push_control_and_import_children(parent.ast, strings, filter, out);
    push_clause_children(parent, strings, filter, out);
    children_expr::push_comp_children(parent.ast, strings, filter, out);
    children_expr::push_string_part_children(parent.ast, strings, filter, out);
    children_expr::push_pattern_children(parent.ast, strings, filter, out);
}

/// Direct children of modules, definitions, return/delete, and assignments.
fn push_def_and_assign_children<'ast>(
    parent_ast: AnyNodeRef<'ast>,
    strings: StringContext,
    filter: ChildFilter,
    out: &mut Vec<PyNode<'ast>>,
) {
    let mut push = |ast: AnyNodeRef<'ast>, field: Field| {
        children_expr::push_child_if(parent_ast, strings, filter, ast, field, out);
    };
    if let AnyNodeRef::ModModule(module) = parent_ast {
        for stmt in &module.body {
            push(AnyNodeRef::from(stmt), Field::Body);
        }
    } else if let AnyNodeRef::ModExpression(module) = parent_ast {
        push(AnyNodeRef::from(module.body.as_ref()), Field::Body);
    } else if let AnyNodeRef::StmtFunctionDef(func) = parent_ast {
        for dec in &func.decorator_list {
            push(AnyNodeRef::Decorator(dec), Field::DecoratorList);
        }
        push(AnyNodeRef::Identifier(&func.name), Field::Name);
        if let Some(tp) = &func.type_params {
            push(AnyNodeRef::TypeParams(tp.as_ref()), Field::TypeParams);
        }
        push(AnyNodeRef::Parameters(func.parameters.as_ref()), Field::Args);
        if let Some(ret) = &func.returns {
            push(AnyNodeRef::from(ret.as_ref()), Field::Returns);
        }
        for stmt in &func.body {
            push(AnyNodeRef::from(stmt), Field::Body);
        }
    } else if let AnyNodeRef::StmtClassDef(cls) = parent_ast {
        for dec in &cls.decorator_list {
            push(AnyNodeRef::Decorator(dec), Field::DecoratorList);
        }
        push(AnyNodeRef::Identifier(&cls.name), Field::Name);
        if let Some(tp) = &cls.type_params {
            push(AnyNodeRef::TypeParams(tp.as_ref()), Field::TypeParams);
        }
        if let Some(args) = &cls.arguments {
            push(AnyNodeRef::Arguments(args.as_ref()), Field::None);
        }
        for stmt in &cls.body {
            push(AnyNodeRef::from(stmt), Field::Body);
        }
    } else if let AnyNodeRef::StmtReturn(stmt) = parent_ast {
        if let Some(val) = &stmt.value {
            push(AnyNodeRef::from(val.as_ref()), Field::Value);
        }
    } else if let AnyNodeRef::StmtDelete(stmt) = parent_ast {
        for target in &stmt.targets {
            push(AnyNodeRef::from(target), Field::Targets);
        }
    } else if let AnyNodeRef::StmtTypeAlias(stmt) = parent_ast {
        push(AnyNodeRef::from(stmt.name.as_ref()), Field::Name);
        if let Some(tp) = &stmt.type_params {
            push(AnyNodeRef::TypeParams(tp.as_ref()), Field::TypeParams);
        }
        push(AnyNodeRef::from(stmt.value.as_ref()), Field::Value);
    } else if let AnyNodeRef::StmtAssign(stmt) = parent_ast {
        for target in &stmt.targets {
            push(AnyNodeRef::from(target), Field::Targets);
        }
        push(AnyNodeRef::from(stmt.value.as_ref()), Field::Value);
    } else if let AnyNodeRef::StmtAugAssign(stmt) = parent_ast {
        push(AnyNodeRef::from(stmt.target.as_ref()), Field::Target);
        push(AnyNodeRef::from(stmt.value.as_ref()), Field::Value);
    } else if let AnyNodeRef::StmtAnnAssign(stmt) = parent_ast {
        push(AnyNodeRef::from(stmt.target.as_ref()), Field::Target);
        push(AnyNodeRef::from(stmt.annotation.as_ref()), Field::Annotation);
        if let Some(val) = &stmt.value {
            push(AnyNodeRef::from(val.as_ref()), Field::Value);
        }
    } else {
        // Other node families are dispatched by `push_children_direct`.
    }
}

/// Direct children of control-flow statements.
fn push_control_children<'ast>(
    parent_ast: AnyNodeRef<'ast>,
    strings: StringContext,
    filter: ChildFilter,
    out: &mut Vec<PyNode<'ast>>,
) {
    let mut push = |ast: AnyNodeRef<'ast>, field: Field| {
        children_expr::push_child_if(parent_ast, strings, filter, ast, field, out);
    };
    if let AnyNodeRef::StmtFor(stmt) = parent_ast {
        push(AnyNodeRef::from(stmt.target.as_ref()), Field::Target);
        push(AnyNodeRef::from(stmt.iter.as_ref()), Field::Iter);
        for item in &stmt.body {
            push(AnyNodeRef::from(item), Field::Body);
        }
        for item in &stmt.orelse {
            push(AnyNodeRef::from(item), Field::Orelse);
        }
    } else if let AnyNodeRef::StmtWhile(stmt) = parent_ast {
        push(AnyNodeRef::from(stmt.test.as_ref()), Field::Test);
        for item in &stmt.body {
            push(AnyNodeRef::from(item), Field::Body);
        }
        for item in &stmt.orelse {
            push(AnyNodeRef::from(item), Field::Orelse);
        }
    } else if let AnyNodeRef::StmtIf(stmt) = parent_ast {
        push(AnyNodeRef::from(stmt.test.as_ref()), Field::Test);
        for item in &stmt.body {
            push(AnyNodeRef::from(item), Field::Body);
        }
        for clause in &stmt.elif_else_clauses {
            push(AnyNodeRef::ElifElseClause(clause), Field::Orelse);
        }
    } else if let AnyNodeRef::ElifElseClause(clause) = parent_ast {
        if let Some(test) = &clause.test {
            push(AnyNodeRef::from(test), Field::Test);
        }
        for item in &clause.body {
            push(AnyNodeRef::from(item), Field::Body);
        }
    } else if let AnyNodeRef::StmtWith(stmt) = parent_ast {
        for item in &stmt.items {
            push(AnyNodeRef::WithItem(item), Field::Items);
        }
        for item in &stmt.body {
            push(AnyNodeRef::from(item), Field::Body);
        }
    } else if let AnyNodeRef::WithItem(item) = parent_ast {
        push(AnyNodeRef::from(&item.context_expr), Field::ContextExpr);
        if let Some(vars) = &item.optional_vars {
            push(AnyNodeRef::from(vars.as_ref()), Field::OptionalVars);
        }
    } else if let AnyNodeRef::StmtMatch(stmt) = parent_ast {
        push(AnyNodeRef::from(stmt.subject.as_ref()), Field::Subject);
        for case in &stmt.cases {
            push(AnyNodeRef::MatchCase(case), Field::Cases);
        }
    } else if let AnyNodeRef::MatchCase(case) = parent_ast {
        push(AnyNodeRef::from(&case.pattern), Field::Pattern);
        if let Some(guard) = &case.guard {
            push(AnyNodeRef::from(guard.as_ref()), Field::Guard);
        }
        for item in &case.body {
            push(AnyNodeRef::from(item), Field::Body);
        }
    } else {
        // Exception, import, and expression statements handled by sibling helper.
    }
}

/// Direct children of control-flow, exception, import, and expression statements.
fn push_control_and_import_children<'ast>(
    parent_ast: AnyNodeRef<'ast>,
    strings: StringContext,
    filter: ChildFilter,
    out: &mut Vec<PyNode<'ast>>,
) {
    push_control_children(parent_ast, strings, filter, out);
    let mut push = |ast: AnyNodeRef<'ast>, field: Field| {
        children_expr::push_child_if(parent_ast, strings, filter, ast, field, out);
    };
    if let AnyNodeRef::StmtRaise(stmt) = parent_ast {
        if let Some(exc) = &stmt.exc {
            push(AnyNodeRef::from(exc.as_ref()), Field::Exc);
        }
        if let Some(cause) = &stmt.cause {
            push(AnyNodeRef::from(cause.as_ref()), Field::Cause);
        }
    } else if let AnyNodeRef::StmtTry(stmt) = parent_ast {
        for item in &stmt.body {
            push(AnyNodeRef::from(item), Field::Body);
        }
        for handler in &stmt.handlers {
            push(AnyNodeRef::from(handler), Field::Handlers);
        }
        for item in &stmt.orelse {
            push(AnyNodeRef::from(item), Field::Orelse);
        }
        for item in &stmt.finalbody {
            push(AnyNodeRef::from(item), Field::Finalbody);
        }
    } else if let AnyNodeRef::ExceptHandlerExceptHandler(handler) = parent_ast {
        if let Some(ty) = &handler.type_ {
            push(AnyNodeRef::from(ty.as_ref()), Field::Type);
        }
        if let Some(name) = &handler.name {
            push(AnyNodeRef::Identifier(name), Field::Name);
        }
        for item in &handler.body {
            push(AnyNodeRef::from(item), Field::Body);
        }
    } else if let AnyNodeRef::StmtAssert(stmt) = parent_ast {
        push(AnyNodeRef::from(stmt.test.as_ref()), Field::Test);
        if let Some(msg) = &stmt.msg {
            push(AnyNodeRef::from(msg.as_ref()), Field::Msg);
        }
    } else {
        push_import_and_expr_stmt_children(parent_ast, strings, filter, out);
    }
}

/// Direct children of import, alias, scope-directive, and expression statements.
fn push_import_and_expr_stmt_children<'ast>(
    parent_ast: AnyNodeRef<'ast>,
    strings: StringContext,
    filter: ChildFilter,
    out: &mut Vec<PyNode<'ast>>,
) {
    let mut push = |ast: AnyNodeRef<'ast>, field: Field| {
        children_expr::push_child_if(parent_ast, strings, filter, ast, field, out);
    };
    if let AnyNodeRef::StmtImport(stmt) = parent_ast {
        for alias in &stmt.names {
            push(AnyNodeRef::Alias(alias), Field::Names);
        }
    } else if let AnyNodeRef::StmtImportFrom(stmt) = parent_ast {
        if let Some(module) = &stmt.module {
            push(AnyNodeRef::Identifier(module), Field::Module);
        }
        for alias in &stmt.names {
            push(AnyNodeRef::Alias(alias), Field::Names);
        }
    } else if let AnyNodeRef::Alias(alias) = parent_ast {
        push(AnyNodeRef::Identifier(&alias.name), Field::Name);
        if let Some(asname) = &alias.asname {
            push(AnyNodeRef::Identifier(asname), Field::Asname);
        }
    } else if let AnyNodeRef::StmtGlobal(stmt) = parent_ast {
        for name in &stmt.names {
            push(AnyNodeRef::Identifier(name), Field::Names);
        }
    } else if let AnyNodeRef::StmtNonlocal(stmt) = parent_ast {
        for name in &stmt.names {
            push(AnyNodeRef::Identifier(name), Field::Names);
        }
    } else if let AnyNodeRef::StmtExpr(stmt) = parent_ast {
        push(AnyNodeRef::from(stmt.value.as_ref()), Field::Value);
    } else {
        // Control and exception statements handled above.
    }
}

/// Direct children of decorators and PEP 695 type parameters.
fn push_clause_children<'ast>(
    parent: PyNode<'ast>,
    strings: StringContext,
    filter: ChildFilter,
    out: &mut Vec<PyNode<'ast>>,
) {
    let parent_ast = parent.ast;
    let mut push = |ast: AnyNodeRef<'ast>, field: Field| {
        children_expr::push_child_if(parent_ast, strings, filter, ast, field, out);
    };
    if let AnyNodeRef::Decorator(dec) = parent_ast {
        push(AnyNodeRef::from(&dec.expression), Field::None);
    } else if let AnyNodeRef::TypeParams(tp) = parent_ast {
        for param in &tp.type_params {
            push(AnyNodeRef::from(param), Field::None);
        }
    } else if let AnyNodeRef::TypeParamTypeVar(tp) = parent_ast {
        push(AnyNodeRef::Identifier(&tp.name), Field::Name);
        if let Some(bound) = &tp.bound {
            push(AnyNodeRef::from(bound.as_ref()), Field::Bound);
        }
        if let Some(default) = &tp.default {
            push(AnyNodeRef::from(default.as_ref()), Field::DefaultValue);
        }
    } else if let AnyNodeRef::TypeParamTypeVarTuple(tp) = parent_ast {
        push(AnyNodeRef::Identifier(&tp.name), Field::Name);
        if let Some(default) = &tp.default {
            push(AnyNodeRef::from(default.as_ref()), Field::DefaultValue);
        }
    } else if let AnyNodeRef::TypeParamParamSpec(tp) = parent_ast {
        push(AnyNodeRef::Identifier(&tp.name), Field::Name);
        if let Some(default) = &tp.default {
            push(AnyNodeRef::from(default.as_ref()), Field::DefaultValue);
        }
    } else {
        push_param_and_arg_children(parent, strings, filter, out);
    }
}

/// Direct children of parameters, arguments, and keywords.
fn push_param_and_arg_children<'ast>(
    parent: PyNode<'ast>,
    strings: StringContext,
    filter: ChildFilter,
    out: &mut Vec<PyNode<'ast>>,
) {
    let parent_ast = parent.ast;
    let mut push = |ast: AnyNodeRef<'ast>, field: Field| {
        children_expr::push_child_if(parent_ast, strings, filter, ast, field, out);
    };
    if let AnyNodeRef::Parameters(params) = parent_ast {
        for param in &params.posonlyargs {
            push(AnyNodeRef::ParameterWithDefault(param), Field::Posonlyargs);
        }
        for param in &params.args {
            push(AnyNodeRef::ParameterWithDefault(param), Field::Args);
        }
        if let Some(vararg) = &params.vararg {
            push(AnyNodeRef::Parameter(vararg.as_ref()), Field::Vararg);
        }
        for param in &params.kwonlyargs {
            push(AnyNodeRef::ParameterWithDefault(param), Field::Kwonlyargs);
        }
        if let Some(kwarg) = &params.kwarg {
            push(AnyNodeRef::Parameter(kwarg.as_ref()), Field::Kwarg);
        }
    } else if let AnyNodeRef::ParameterWithDefault(param) = parent_ast {
        push(AnyNodeRef::Parameter(&param.parameter), parent.field);
        let defaults = if parent.field == Field::Kwonlyargs {
            Field::KwDefaults
        } else {
            Field::Defaults
        };
        if let Some(default) = &param.default {
            push(AnyNodeRef::from(default.as_ref()), defaults);
        }
    } else if let AnyNodeRef::Parameter(param) = parent_ast {
        push(AnyNodeRef::Identifier(&param.name), Field::Arg);
        if let Some(ann) = &param.annotation {
            push(AnyNodeRef::from(ann.as_ref()), Field::Annotation);
        }
    } else if let AnyNodeRef::Arguments(args) = parent_ast {
        let positional = if matches!(
            parent.parent,
            ParentNode::Node(AnyNodeRef::StmtClassDef(_))
        ) {
            Field::Bases
        } else {
            Field::Args
        };
        for arg in args.iter_source_order() {
            match arg {
                ArgOrKeyword::Arg(expr) => push(AnyNodeRef::from(expr), positional),
                ArgOrKeyword::Keyword(kw) => push(AnyNodeRef::Keyword(kw), Field::Keywords),
            }
        }
    } else if let AnyNodeRef::Keyword(kw) = parent_ast {
        if let Some(arg) = &kw.arg {
            push(AnyNodeRef::Identifier(arg), Field::Arg);
        }
        push(AnyNodeRef::from(&kw.value), Field::Value);
    } else {
        // Dispatched by `push_clause_children`.
    }
}
