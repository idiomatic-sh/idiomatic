//! Direct child enumeration for `ruff_tree` statements, declarations, and parameters.

use super::super::schemas;
use super::super::types::{AnnotationOrigin, ParentNode, PyNode, StringContext};
use super::children_expr::{self, AllSink, ChildEmit, FilteredSink};
use crate::domain::labels::types::Field;
use ruff_python_ast::{AnyNodeRef, ArgOrKeyword, NodeKind as RuffNode, Stmt};
use ryo_language::{FieldCode, Flag};

/// Append direct child productions of `parent` in exact source order with ASDL field roles.
pub(in super::super) fn push_children<'ast>(parent: PyNode<'ast>, out: &mut Vec<PyNode<'ast>>) {
    let mut sink = AllSink(out);
    emit_children(parent, &mut sink);
}

/// Append direct child productions of `parent` matching `wanted` in exact source order.
pub(in super::super) fn push_field_children<'ast>(
    parent: PyNode<'ast>,
    wanted: FieldCode,
    out: &mut Vec<PyNode<'ast>>,
) {
    let mut sink = FilteredSink { wanted, out };
    emit_children(parent, &mut sink);
}

/// Emit a slice of statement nodes under `field` in exact source order.
#[inline]
fn emit_stmts<'ast, S>(
    parent_ast: AnyNodeRef<'ast>,
    strings: StringContext,
    origin: AnnotationOrigin,
    stmts: &'ast [Stmt],
    field: Field,
    sink: &mut S,
) where
    S: ChildEmit<'ast>,
{
    for stmt in stmts {
        sink.emit(parent_ast, strings, origin, AnyNodeRef::from(stmt), field);
    }
}

/// Emit direct children for module, function, and class declarations.
#[inline]
fn emit_decl_and_assign_children<'ast, S>(
    parent_ast: AnyNodeRef<'ast>,
    strings: StringContext,
    origin: AnnotationOrigin,
    sink: &mut S,
) -> Flag
where
    S: ChildEmit<'ast>,
{
    if let AnyNodeRef::ModModule(module) = parent_ast {
        emit_stmts(parent_ast, strings, origin, &module.body, Field::Body, sink);
    } else if let AnyNodeRef::ModExpression(module) = parent_ast {
        sink.emit_expr(
            parent_ast,
            strings,
            origin,
            module.body.as_ref(),
            Field::Body,
        );
    } else if let AnyNodeRef::StmtFunctionDef(func) = parent_ast {
        for dec in &func.decorator_list {
            sink.emit(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::Decorator(dec),
                Field::DecoratorList,
            );
        }
        sink.emit_ident(parent_ast, strings, origin, &func.name, Field::Name);
        if let Some(tp) = &func.type_params {
            sink.emit(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::TypeParams(tp.as_ref()),
                Field::TypeParams,
            );
        }
        sink.emit(
            parent_ast,
            strings,
            origin,
            AnyNodeRef::Parameters(func.parameters.as_ref()),
            Field::Args,
        );
        if let Some(ret) = &func.returns {
            sink.emit_expr(parent_ast, strings, origin, ret.as_ref(), Field::Returns);
        }
        emit_stmts(parent_ast, strings, origin, &func.body, Field::Body, sink);
    } else if let AnyNodeRef::StmtClassDef(cls) = parent_ast {
        for dec in &cls.decorator_list {
            sink.emit(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::Decorator(dec),
                Field::DecoratorList,
            );
        }
        sink.emit_ident(parent_ast, strings, origin, &cls.name, Field::Name);
        if let Some(tp) = &cls.type_params {
            sink.emit(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::TypeParams(tp.as_ref()),
                Field::TypeParams,
            );
        }
        if let Some(args) = &cls.arguments {
            sink.emit(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::Arguments(args.as_ref()),
                Field::None,
            );
        }
        emit_stmts(parent_ast, strings, origin, &cls.body, Field::Body, sink);
    } else {
        return emit_assign_stmt_children(parent_ast, strings, origin, sink);
    }
    Flag::Raised
}

/// Emit direct children for return, delete, type-alias, and assignment statements.
fn emit_assign_stmt_children<'ast, S>(
    parent_ast: AnyNodeRef<'ast>,
    strings: StringContext,
    origin: AnnotationOrigin,
    sink: &mut S,
) -> Flag
where
    S: ChildEmit<'ast>,
{
    if let AnyNodeRef::StmtReturn(stmt) = parent_ast {
        if let Some(val) = &stmt.value {
            sink.emit_expr(parent_ast, strings, origin, val.as_ref(), Field::Value);
        }
    } else if let AnyNodeRef::StmtDelete(stmt) = parent_ast {
        for target in &stmt.targets {
            sink.emit_expr(parent_ast, strings, origin, target, Field::Targets);
        }
    } else if let AnyNodeRef::StmtTypeAlias(stmt) = parent_ast {
        sink.emit_expr(parent_ast, strings, origin, stmt.name.as_ref(), Field::Name);
        if let Some(tp) = &stmt.type_params {
            sink.emit(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::TypeParams(tp.as_ref()),
                Field::TypeParams,
            );
        }
        sink.emit_expr(
            parent_ast,
            strings,
            origin,
            stmt.value.as_ref(),
            Field::Value,
        );
    } else if let AnyNodeRef::StmtAssign(stmt) = parent_ast {
        for target in &stmt.targets {
            sink.emit_expr(parent_ast, strings, origin, target, Field::Targets);
        }
        sink.emit_expr(
            parent_ast,
            strings,
            origin,
            stmt.value.as_ref(),
            Field::Value,
        );
    } else if let AnyNodeRef::StmtAugAssign(stmt) = parent_ast {
        sink.emit_expr(
            parent_ast,
            strings,
            origin,
            stmt.target.as_ref(),
            Field::Target,
        );
        sink.emit_expr(
            parent_ast,
            strings,
            origin,
            stmt.value.as_ref(),
            Field::Value,
        );
    } else if let AnyNodeRef::StmtAnnAssign(stmt) = parent_ast {
        sink.emit_expr(
            parent_ast,
            strings,
            origin,
            stmt.target.as_ref(),
            Field::Target,
        );
        sink.emit_expr(
            parent_ast,
            strings,
            origin,
            stmt.annotation.as_ref(),
            Field::Annotation,
        );
        if let Some(val) = &stmt.value {
            sink.emit_expr(parent_ast, strings, origin, val.as_ref(), Field::Value);
        }
    } else {
        return Flag::Lowered;
    }
    Flag::Raised
}

/// Emit direct children for control-flow statements (`for`, `while`, `if`, `with`, `match`).
fn emit_control_stmt_children<'ast, S>(
    parent_ast: AnyNodeRef<'ast>,
    strings: StringContext,
    origin: AnnotationOrigin,
    sink: &mut S,
) -> Flag
where
    S: ChildEmit<'ast>,
{
    if let AnyNodeRef::StmtFor(stmt) = parent_ast {
        sink.emit_expr(
            parent_ast,
            strings,
            origin,
            stmt.target.as_ref(),
            Field::Target,
        );
        sink.emit_expr(parent_ast, strings, origin, stmt.iter.as_ref(), Field::Iter);
        emit_stmts(parent_ast, strings, origin, &stmt.body, Field::Body, sink);
        emit_stmts(
            parent_ast,
            strings,
            origin,
            &stmt.orelse,
            Field::Orelse,
            sink,
        );
    } else if let AnyNodeRef::StmtWhile(stmt) = parent_ast {
        sink.emit_expr(parent_ast, strings, origin, stmt.test.as_ref(), Field::Test);
        emit_stmts(parent_ast, strings, origin, &stmt.body, Field::Body, sink);
        emit_stmts(
            parent_ast,
            strings,
            origin,
            &stmt.orelse,
            Field::Orelse,
            sink,
        );
    } else if let AnyNodeRef::StmtIf(stmt) = parent_ast {
        sink.emit_expr(parent_ast, strings, origin, stmt.test.as_ref(), Field::Test);
        emit_stmts(parent_ast, strings, origin, &stmt.body, Field::Body, sink);
        for clause in &stmt.elif_else_clauses {
            sink.emit(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::ElifElseClause(clause),
                Field::Orelse,
            );
        }
    } else if let AnyNodeRef::ElifElseClause(clause) = parent_ast {
        if let Some(test) = &clause.test {
            sink.emit_expr(parent_ast, strings, origin, test, Field::Test);
        }
        emit_stmts(parent_ast, strings, origin, &clause.body, Field::Body, sink);
    } else {
        return emit_with_and_match_children(parent_ast, strings, origin, sink);
    }
    Flag::Raised
}

/// Emit direct children for `with`, `with_item`, `match`, and `match_case` productions.
fn emit_with_and_match_children<'ast, S>(
    parent_ast: AnyNodeRef<'ast>,
    strings: StringContext,
    origin: AnnotationOrigin,
    sink: &mut S,
) -> Flag
where
    S: ChildEmit<'ast>,
{
    if let AnyNodeRef::StmtWith(stmt) = parent_ast {
        for item in &stmt.items {
            sink.emit(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::WithItem(item),
                Field::Items,
            );
        }
        emit_stmts(parent_ast, strings, origin, &stmt.body, Field::Body, sink);
    } else if let AnyNodeRef::WithItem(item) = parent_ast {
        sink.emit_expr(
            parent_ast,
            strings,
            origin,
            &item.context_expr,
            Field::ContextExpr,
        );
        if let Some(vars) = &item.optional_vars {
            sink.emit_expr(
                parent_ast,
                strings,
                origin,
                vars.as_ref(),
                Field::OptionalVars,
            );
        }
    } else if let AnyNodeRef::StmtMatch(stmt) = parent_ast {
        sink.emit_expr(
            parent_ast,
            strings,
            origin,
            stmt.subject.as_ref(),
            Field::Subject,
        );
        for case in &stmt.cases {
            sink.emit(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::MatchCase(case),
                Field::Cases,
            );
        }
    } else if let AnyNodeRef::MatchCase(case) = parent_ast {
        sink.emit(
            parent_ast,
            strings,
            origin,
            AnyNodeRef::from(&case.pattern),
            Field::Pattern,
        );
        if let Some(guard) = &case.guard {
            sink.emit_expr(parent_ast, strings, origin, guard.as_ref(), Field::Guard);
        }
        emit_stmts(parent_ast, strings, origin, &case.body, Field::Body, sink);
    } else {
        return Flag::Lowered;
    }
    Flag::Raised
}

/// Emit direct children for exception, import, scope, and expression statements.
fn emit_misc_stmt_children<'ast, S>(
    parent_ast: AnyNodeRef<'ast>,
    strings: StringContext,
    origin: AnnotationOrigin,
    sink: &mut S,
) -> Flag
where
    S: ChildEmit<'ast>,
{
    if let AnyNodeRef::StmtRaise(stmt) = parent_ast {
        if let Some(exc) = &stmt.exc {
            sink.emit_expr(parent_ast, strings, origin, exc.as_ref(), Field::Exc);
        }
        if let Some(cause) = &stmt.cause {
            sink.emit_expr(parent_ast, strings, origin, cause.as_ref(), Field::Cause);
        }
    } else if let AnyNodeRef::StmtTry(stmt) = parent_ast {
        emit_stmts(parent_ast, strings, origin, &stmt.body, Field::Body, sink);
        for handler in &stmt.handlers {
            sink.emit(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::from(handler),
                Field::Handlers,
            );
        }
        emit_stmts(
            parent_ast,
            strings,
            origin,
            &stmt.orelse,
            Field::Orelse,
            sink,
        );
        emit_stmts(
            parent_ast,
            strings,
            origin,
            &stmt.finalbody,
            Field::Finalbody,
            sink,
        );
    } else if let AnyNodeRef::ExceptHandlerExceptHandler(handler) = parent_ast {
        if let Some(ty) = &handler.type_ {
            sink.emit_expr(parent_ast, strings, origin, ty.as_ref(), Field::Type);
        }
        if let Some(name) = &handler.name {
            sink.emit_ident(parent_ast, strings, origin, name, Field::Name);
        }
        emit_stmts(
            parent_ast,
            strings,
            origin,
            &handler.body,
            Field::Body,
            sink,
        );
    } else if let AnyNodeRef::StmtAssert(stmt) = parent_ast {
        sink.emit_expr(parent_ast, strings, origin, stmt.test.as_ref(), Field::Test);
        if let Some(msg) = &stmt.msg {
            sink.emit_expr(parent_ast, strings, origin, msg.as_ref(), Field::Msg);
        }
    } else {
        return emit_import_and_scope_stmt_children(parent_ast, strings, origin, sink);
    }
    Flag::Raised
}

/// Emit direct children for import, alias, global/nonlocal, and expression statements.
fn emit_import_and_scope_stmt_children<'ast, S>(
    parent_ast: AnyNodeRef<'ast>,
    strings: StringContext,
    origin: AnnotationOrigin,
    sink: &mut S,
) -> Flag
where
    S: ChildEmit<'ast>,
{
    if let AnyNodeRef::StmtImport(stmt) = parent_ast {
        for alias in &stmt.names {
            sink.emit(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::Alias(alias),
                Field::Names,
            );
        }
    } else if let AnyNodeRef::StmtImportFrom(stmt) = parent_ast {
        if let Some(module) = &stmt.module {
            sink.emit_ident(parent_ast, strings, origin, module, Field::Module);
        }
        for alias in &stmt.names {
            sink.emit(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::Alias(alias),
                Field::Names,
            );
        }
    } else if let AnyNodeRef::Alias(alias) = parent_ast {
        sink.emit_ident(parent_ast, strings, origin, &alias.name, Field::Name);
        if let Some(asname) = &alias.asname {
            sink.emit_ident(parent_ast, strings, origin, asname, Field::Asname);
        }
    } else if let AnyNodeRef::StmtGlobal(stmt) = parent_ast {
        for name in &stmt.names {
            sink.emit_ident(parent_ast, strings, origin, name, Field::Names);
        }
    } else if let AnyNodeRef::StmtNonlocal(stmt) = parent_ast {
        for name in &stmt.names {
            sink.emit_ident(parent_ast, strings, origin, name, Field::Names);
        }
    } else if let AnyNodeRef::StmtExpr(stmt) = parent_ast {
        sink.emit_expr(
            parent_ast,
            strings,
            origin,
            stmt.value.as_ref(),
            Field::Value,
        );
    } else {
        return Flag::Lowered;
    }
    Flag::Raised
}

/// Emit direct children for decorators, type parameters, function parameters, and call arguments.
fn emit_param_and_arg_children<'ast, S>(
    parent: PyNode<'ast>,
    strings: StringContext,
    origin: AnnotationOrigin,
    sink: &mut S,
) -> Flag
where
    S: ChildEmit<'ast>,
{
    let parent_ast = parent.ast;
    if let AnyNodeRef::Decorator(dec) = parent_ast {
        sink.emit_expr(parent_ast, strings, origin, &dec.expression, Field::None);
    } else if let AnyNodeRef::TypeParams(tp) = parent_ast {
        for param in &tp.type_params {
            sink.emit(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::from(param),
                Field::None,
            );
        }
    } else if let AnyNodeRef::TypeParamTypeVar(tp) = parent_ast {
        sink.emit_ident(parent_ast, strings, origin, &tp.name, Field::Name);
        if let Some(bound) = &tp.bound {
            sink.emit_expr(parent_ast, strings, origin, bound.as_ref(), Field::Bound);
        }
        if let Some(default) = &tp.default {
            sink.emit_expr(
                parent_ast,
                strings,
                origin,
                default.as_ref(),
                Field::DefaultValue,
            );
        }
    } else if let AnyNodeRef::TypeParamTypeVarTuple(tp) = parent_ast {
        sink.emit_ident(parent_ast, strings, origin, &tp.name, Field::Name);
        if let Some(default) = &tp.default {
            sink.emit_expr(
                parent_ast,
                strings,
                origin,
                default.as_ref(),
                Field::DefaultValue,
            );
        }
    } else if let AnyNodeRef::TypeParamParamSpec(tp) = parent_ast {
        sink.emit_ident(parent_ast, strings, origin, &tp.name, Field::Name);
        if let Some(default) = &tp.default {
            sink.emit_expr(
                parent_ast,
                strings,
                origin,
                default.as_ref(),
                Field::DefaultValue,
            );
        }
    } else {
        return emit_call_param_children(parent, strings, origin, sink);
    }
    Flag::Raised
}

/// Emit direct children for function parameter lists, call arguments, and keyword arguments.
fn emit_call_param_children<'ast, S>(
    parent: PyNode<'ast>,
    strings: StringContext,
    origin: AnnotationOrigin,
    sink: &mut S,
) -> Flag
where
    S: ChildEmit<'ast>,
{
    let parent_ast = parent.ast;
    if let AnyNodeRef::Parameters(params) = parent_ast {
        for param in &params.posonlyargs {
            sink.emit(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::ParameterWithDefault(param),
                Field::Posonlyargs,
            );
        }
        for param in &params.args {
            sink.emit(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::ParameterWithDefault(param),
                Field::Args,
            );
        }
        if let Some(vararg) = &params.vararg {
            sink.emit(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::Parameter(vararg.as_ref()),
                Field::Vararg,
            );
        }
        for param in &params.kwonlyargs {
            sink.emit(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::ParameterWithDefault(param),
                Field::Kwonlyargs,
            );
        }
        if let Some(kwarg) = &params.kwarg {
            sink.emit(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::Parameter(kwarg.as_ref()),
                Field::Kwarg,
            );
        }
    } else if let AnyNodeRef::ParameterWithDefault(param) = parent_ast {
        sink.emit(
            parent_ast,
            strings,
            origin,
            AnyNodeRef::Parameter(&param.parameter),
            parent.field,
        );
        let defaults = if parent.field == Field::Kwonlyargs {
            Field::KwDefaults
        } else {
            Field::Defaults
        };
        if let Some(default) = &param.default {
            sink.emit_expr(parent_ast, strings, origin, default.as_ref(), defaults);
        }
    } else if let AnyNodeRef::Parameter(param) = parent_ast {
        sink.emit_ident(parent_ast, strings, origin, &param.name, Field::Arg);
        if let Some(ann) = &param.annotation {
            sink.emit_expr(parent_ast, strings, origin, ann.as_ref(), Field::Annotation);
        }
    } else if let AnyNodeRef::Arguments(args) = parent_ast {
        let positional = if matches!(parent.parent, ParentNode::Node(AnyNodeRef::StmtClassDef(_))) {
            Field::Bases
        } else {
            Field::Args
        };
        for arg in args.iter_source_order() {
            match arg {
                ArgOrKeyword::Arg(expr) => {
                    sink.emit_expr(parent_ast, strings, origin, expr, positional);
                }
                ArgOrKeyword::Keyword(kw) => {
                    sink.emit(
                        parent_ast,
                        strings,
                        origin,
                        AnyNodeRef::Keyword(kw),
                        Field::Keywords,
                    );
                }
            }
        }
    } else if let AnyNodeRef::Keyword(kw) = parent_ast {
        if let Some(arg) = &kw.arg {
            sink.emit_ident(parent_ast, strings, origin, arg, Field::Arg);
        }
        sink.emit_expr(parent_ast, strings, origin, &kw.value, Field::Value);
    } else {
        return Flag::Lowered;
    }
    Flag::Raised
}

/// Emit direct child productions of `parent` into `sink` in exact source order.
#[inline]
pub(super) fn emit_children<'ast, S>(parent: PyNode<'ast>, sink: &mut S)
where
    S: ChildEmit<'ast>,
{
    let parent_ast = parent.ast;
    if schemas::is_leaf(parent_ast) == Flag::Raised {
        return;
    }
    let kind = parent_ast.kind();
    let strings = if kind == RuffNode::ExprFString {
        StringContext::Formatted
    } else if kind == RuffNode::ExprTString {
        StringContext::Template
    } else {
        parent.strings
    };
    let origin = parent.origin;
    if emit_decl_and_assign_children(parent_ast, strings, origin, sink) == Flag::Raised {
        return;
    }
    if emit_control_stmt_children(parent_ast, strings, origin, sink) == Flag::Raised {
        return;
    }
    if emit_misc_stmt_children(parent_ast, strings, origin, sink) == Flag::Raised {
        return;
    }
    if emit_param_and_arg_children(parent, strings, origin, sink) == Flag::Raised {
        return;
    }
    children_expr::emit_expr_and_pattern_children(parent_ast, strings, origin, sink);
}
