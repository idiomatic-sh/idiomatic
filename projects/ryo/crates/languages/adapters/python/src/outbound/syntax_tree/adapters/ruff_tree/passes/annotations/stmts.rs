//! Iterative statement traversal for PEP 484 stringized annotation discovery.

use super::super::super::types::{AnnotationOrigin, SourceText, StringAnnotations};
use super::{AnnotationDialect, NestingDepth, OuterSpan, visit_ann_expr};
use ruff_python_ast::{
    ExceptHandler, Expr, Parameters, Stmt, StmtClassDef, StmtFunctionDef, TypeParam, TypeParams,
};

/// Iteratively walk statements looking for annotation positions and typing helper calls.
pub(super) fn visit_stmts<'a, D>(
    stmts: &'a [Stmt],
    source: SourceText<'_>,
    expr_stack: &mut Vec<&'a Expr>,
    out: &mut StringAnnotations,
) where
    D: AnnotationDialect,
{
    let mut stack: Vec<&'a Stmt> = Vec::with_capacity(stmts.len());
    stack.extend(stmts.iter().rev());
    while let Some(stmt) = stack.pop() {
        visit_stmt::<D>(stmt, source, expr_stack, out, &mut stack);
    }
}

/// Visit a function definition for parameter/return annotations, decorators, and queued body statements.
fn visit_function_stmt<'a, D>(
    func: &'a StmtFunctionDef,
    source: SourceText<'_>,
    expr_stack: &mut Vec<&'a Expr>,
    out: &mut StringAnnotations,
    stmt_stack: &mut Vec<&'a Stmt>,
) where
    D: AnnotationDialect,
{
    if let Some(tp) = &func.type_params {
        visit_type_params(tp, source, out);
    }
    visit_params::<D>(&func.parameters, source, expr_stack, out);
    if let Some(ret) = &func.returns {
        visit_ann_expr(
            ret,
            source,
            AnnotationOrigin::Main,
            OuterSpan::Direct,
            NestingDepth(0),
            out,
        );
    }
    for dec in &func.decorator_list {
        D::on_value_expr(&dec.expression, source, expr_stack, out);
    }
    stmt_stack.extend(func.body.iter().rev());
}

/// Visit a class definition for type parameters, decorators, bases, and queued body statements.
fn visit_class_stmt<'a, D>(
    cls: &'a StmtClassDef,
    source: SourceText<'_>,
    expr_stack: &mut Vec<&'a Expr>,
    out: &mut StringAnnotations,
    stmt_stack: &mut Vec<&'a Stmt>,
) where
    D: AnnotationDialect,
{
    if let Some(tp) = &cls.type_params {
        visit_type_params(tp, source, out);
    }
    for dec in &cls.decorator_list {
        D::on_value_expr(&dec.expression, source, expr_stack, out);
    }
    if let Some(args) = &cls.arguments {
        for arg in &args.args {
            D::on_value_expr(arg, source, expr_stack, out);
        }
        for kw in &args.keywords {
            D::on_value_expr(&kw.value, source, expr_stack, out);
        }
    }
    stmt_stack.extend(cls.body.iter().rev());
}

/// Visit branching/loop/with/try/match statements, pushing body statements onto `stmt_stack`.
fn visit_control_stmt<'a, D>(
    stmt: &'a Stmt,
    source: SourceText<'_>,
    expr_stack: &mut Vec<&'a Expr>,
    out: &mut StringAnnotations,
    stmt_stack: &mut Vec<&'a Stmt>,
) where
    D: AnnotationDialect,
{
    match stmt {
        Stmt::If(stmt_if) => {
            D::on_value_expr(&stmt_if.test, source, expr_stack, out);
            for clause in stmt_if.elif_else_clauses.iter().rev() {
                stmt_stack.extend(clause.body.iter().rev());
                if let Some(test) = &clause.test {
                    D::on_value_expr(test, source, expr_stack, out);
                }
            }
            stmt_stack.extend(stmt_if.body.iter().rev());
        }
        Stmt::For(stmt_for) => {
            D::on_value_expr(&stmt_for.iter, source, expr_stack, out);
            stmt_stack.extend(stmt_for.orelse.iter().rev());
            stmt_stack.extend(stmt_for.body.iter().rev());
        }
        Stmt::While(stmt_while) => {
            D::on_value_expr(&stmt_while.test, source, expr_stack, out);
            stmt_stack.extend(stmt_while.orelse.iter().rev());
            stmt_stack.extend(stmt_while.body.iter().rev());
        }
        Stmt::With(stmt_with) => {
            for item in &stmt_with.items {
                D::on_value_expr(&item.context_expr, source, expr_stack, out);
            }
            stmt_stack.extend(stmt_with.body.iter().rev());
        }
        Stmt::Try(stmt_try) => {
            stmt_stack.extend(stmt_try.finalbody.iter().rev());
            stmt_stack.extend(stmt_try.orelse.iter().rev());
            for handler in stmt_try.handlers.iter().rev() {
                let ExceptHandler::ExceptHandler(except_handler) = handler;
                stmt_stack.extend(except_handler.body.iter().rev());
            }
            stmt_stack.extend(stmt_try.body.iter().rev());
        }
        Stmt::Match(stmt_match) => {
            D::on_value_expr(&stmt_match.subject, source, expr_stack, out);
            for case in stmt_match.cases.iter().rev() {
                stmt_stack.extend(case.body.iter().rev());
            }
        }
        Stmt::FunctionDef(_)
        | Stmt::ClassDef(_)
        | Stmt::AnnAssign(_)
        | Stmt::TypeAlias(_)
        | Stmt::Assign(_)
        | Stmt::AugAssign(_)
        | Stmt::Return(_)
        | Stmt::Expr(_)
        | Stmt::Assert(_)
        | Stmt::Raise(_)
        | Stmt::Delete(_)
        | Stmt::Import(_)
        | Stmt::ImportFrom(_)
        | Stmt::Global(_)
        | Stmt::Nonlocal(_)
        | Stmt::Pass(_)
        | Stmt::Break(_)
        | Stmt::Continue(_)
        | Stmt::IpyEscapeCommand(_) => {}
    }
}

/// Visit one statement for type-annotation slots and push nested body statements onto `stmt_stack`.
fn visit_stmt<'a, D>(
    stmt: &'a Stmt,
    source: SourceText<'_>,
    expr_stack: &mut Vec<&'a Expr>,
    out: &mut StringAnnotations,
    stmt_stack: &mut Vec<&'a Stmt>,
) where
    D: AnnotationDialect,
{
    match stmt {
        Stmt::FunctionDef(func) => {
            visit_function_stmt::<D>(func, source, expr_stack, out, stmt_stack);
        }
        Stmt::ClassDef(cls) => {
            visit_class_stmt::<D>(cls, source, expr_stack, out, stmt_stack);
        }
        Stmt::AnnAssign(ann) => {
            visit_ann_expr(
                &ann.annotation,
                source,
                AnnotationOrigin::Main,
                OuterSpan::Direct,
                NestingDepth(0),
                out,
            );
            if let Some(val) = &ann.value {
                D::on_ann_assign_value(ann, val, source, expr_stack, out);
            }
        }
        Stmt::TypeAlias(alias) => {
            if let Some(tp) = &alias.type_params {
                visit_type_params(tp, source, out);
            }
            visit_ann_expr(
                &alias.value,
                source,
                AnnotationOrigin::Main,
                OuterSpan::Direct,
                NestingDepth(0),
                out,
            );
        }
        Stmt::If(_)
        | Stmt::For(_)
        | Stmt::While(_)
        | Stmt::With(_)
        | Stmt::Try(_)
        | Stmt::Match(_) => {
            visit_control_stmt::<D>(stmt, source, expr_stack, out, stmt_stack);
        }
        Stmt::Assign(assign) => D::on_value_expr(&assign.value, source, expr_stack, out),
        Stmt::AugAssign(assign) => D::on_value_expr(&assign.value, source, expr_stack, out),
        Stmt::Return(ret) => {
            if let Some(val) = &ret.value {
                D::on_value_expr(val, source, expr_stack, out);
            }
        }
        Stmt::Expr(expr) => D::on_value_expr(&expr.value, source, expr_stack, out),
        Stmt::Assert(stmt_assert) => D::on_value_expr(&stmt_assert.test, source, expr_stack, out),
        Stmt::Raise(stmt_raise) => {
            if let Some(exc) = &stmt_raise.exc {
                D::on_value_expr(exc, source, expr_stack, out);
            }
        }
        Stmt::Delete(_)
        | Stmt::Import(_)
        | Stmt::ImportFrom(_)
        | Stmt::Global(_)
        | Stmt::Nonlocal(_)
        | Stmt::Pass(_)
        | Stmt::Break(_)
        | Stmt::Continue(_)
        | Stmt::IpyEscapeCommand(_) => {}
    }
}

/// Visit PEP 695 type-parameter bounds and defaults.
fn visit_type_params(tp: &TypeParams, source: SourceText<'_>, out: &mut StringAnnotations) {
    for param in &tp.type_params {
        match param {
            TypeParam::TypeVar(tv) => {
                if let Some(bound) = &tv.bound {
                    visit_ann_expr(
                        bound,
                        source,
                        AnnotationOrigin::Main,
                        OuterSpan::Direct,
                        NestingDepth(0),
                        out,
                    );
                }
                if let Some(default) = &tv.default {
                    visit_ann_expr(
                        default,
                        source,
                        AnnotationOrigin::Main,
                        OuterSpan::Direct,
                        NestingDepth(0),
                        out,
                    );
                }
            }
            TypeParam::TypeVarTuple(tvt) => {
                if let Some(default) = &tvt.default {
                    visit_ann_expr(
                        default,
                        source,
                        AnnotationOrigin::Main,
                        OuterSpan::Direct,
                        NestingDepth(0),
                        out,
                    );
                }
            }
            TypeParam::ParamSpec(ps) => {
                if let Some(default) = &ps.default {
                    visit_ann_expr(
                        default,
                        source,
                        AnnotationOrigin::Main,
                        OuterSpan::Direct,
                        NestingDepth(0),
                        out,
                    );
                }
            }
        }
    }
}

/// Visit parameter annotations and default value expressions.
fn visit_params<'a, D>(
    params: &'a Parameters,
    source: SourceText<'_>,
    expr_stack: &mut Vec<&'a Expr>,
    out: &mut StringAnnotations,
) where
    D: AnnotationDialect,
{
    for param in params
        .posonlyargs
        .iter()
        .chain(&params.args)
        .chain(&params.kwonlyargs)
    {
        if let Some(ann) = &param.parameter.annotation {
            visit_ann_expr(
                ann,
                source,
                AnnotationOrigin::Main,
                OuterSpan::Direct,
                NestingDepth(0),
                out,
            );
        }
        if let Some(def) = &param.default {
            D::on_value_expr(def, source, expr_stack, out);
        }
    }
    if let Some(va) = &params.vararg
        && let Some(ann) = &va.annotation
    {
        visit_ann_expr(
            ann,
            source,
            AnnotationOrigin::Main,
            OuterSpan::Direct,
            NestingDepth(0),
            out,
        );
    }
    if let Some(ka) = &params.kwarg
        && let Some(ann) = &ka.annotation
    {
        visit_ann_expr(
            ann,
            source,
            AnnotationOrigin::Main,
            OuterSpan::Direct,
            NestingDepth(0),
            out,
        );
    }
}
