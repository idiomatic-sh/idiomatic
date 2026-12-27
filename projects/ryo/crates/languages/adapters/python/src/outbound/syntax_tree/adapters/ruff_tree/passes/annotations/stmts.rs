//! Iterative statement traversal for PEP 484 stringized annotation discovery.

use super::super::super::constants::SEMANTIC_AUX_SOFT_CAP;
use super::super::super::types::AnnotationOrigin;
use super::{AnnotationCollector, AnnotationDialect, NestingDepth, OuterSpan, visit_ann_expr};
use ruff_python_ast::{
    ExceptHandler, Parameters, Stmt, StmtClassDef, StmtFunctionDef, TypeParam, TypeParams,
};

impl<'ast> AnnotationCollector<'ast, '_> {
    /// Iteratively walk statements looking for annotation positions and typing helper calls.
    pub(super) fn visit_stmts<D>(&mut self, stmts: &'ast [Stmt])
    where
        D: AnnotationDialect,
    {
        self.stmt_stack.clear();
        if self.stmt_stack.capacity() > SEMANTIC_AUX_SOFT_CAP {
            self.stmt_stack.shrink_to(SEMANTIC_AUX_SOFT_CAP);
        }
        self.stmt_stack.reserve(stmts.len());
        self.stmt_stack.extend(stmts.iter().rev());
        while let Some(stmt) = self.stmt_stack.pop() {
            match stmt {
                Stmt::FunctionDef(func) => self.visit_function_stmt::<D>(func),
                Stmt::ClassDef(cls) => self.visit_class_stmt::<D>(cls),
                Stmt::AnnAssign(ann) => {
                    visit_ann_expr(
                        &ann.annotation,
                        self.source,
                        AnnotationOrigin::Main,
                        OuterSpan::Direct,
                        NestingDepth(0),
                        &mut self.out,
                    );
                    if let Some(val) = &ann.value {
                        D::on_ann_assign_value(ann, val, self);
                    }
                }
                Stmt::TypeAlias(alias) => {
                    if let Some(tp) = &alias.type_params {
                        self.visit_type_params(tp);
                    }
                    visit_ann_expr(
                        &alias.value,
                        self.source,
                        AnnotationOrigin::Main,
                        OuterSpan::Direct,
                        NestingDepth(0),
                        &mut self.out,
                    );
                }
                Stmt::If(_)
                | Stmt::For(_)
                | Stmt::While(_)
                | Stmt::With(_)
                | Stmt::Try(_)
                | Stmt::Match(_) => self.visit_control_stmt::<D>(stmt),
                Stmt::Assign(assign) => D::on_value_expr(&assign.value, self),
                Stmt::AugAssign(assign) => D::on_value_expr(&assign.value, self),
                Stmt::Return(ret) => {
                    if let Some(val) = &ret.value {
                        D::on_value_expr(val, self);
                    }
                }
                Stmt::Expr(expr) => D::on_value_expr(&expr.value, self),
                Stmt::Assert(stmt_assert) => D::on_value_expr(&stmt_assert.test, self),
                Stmt::Raise(stmt_raise) => {
                    if let Some(exc) = &stmt_raise.exc {
                        D::on_value_expr(exc, self);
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
    }

    /// Visit a function definition for parameter/return annotations, decorators, and queued body statements.
    fn visit_function_stmt<D>(&mut self, func: &'ast StmtFunctionDef)
    where
        D: AnnotationDialect,
    {
        if let Some(tp) = &func.type_params {
            self.visit_type_params(tp);
        }
        self.visit_params::<D>(&func.parameters);
        if let Some(ret) = &func.returns {
            visit_ann_expr(
                ret,
                self.source,
                AnnotationOrigin::Main,
                OuterSpan::Direct,
                NestingDepth(0),
                &mut self.out,
            );
        }
        for dec in &func.decorator_list {
            D::on_value_expr(&dec.expression, self);
        }
        self.stmt_stack.extend(func.body.iter().rev());
    }

    /// Visit a class definition for type parameters, decorators, bases, and queued body statements.
    fn visit_class_stmt<D>(&mut self, cls: &'ast StmtClassDef)
    where
        D: AnnotationDialect,
    {
        if let Some(tp) = &cls.type_params {
            self.visit_type_params(tp);
        }
        for dec in &cls.decorator_list {
            D::on_value_expr(&dec.expression, self);
        }
        if let Some(args) = &cls.arguments {
            for arg in &args.args {
                D::on_value_expr(arg, self);
            }
            for kw in &args.keywords {
                D::on_value_expr(&kw.value, self);
            }
        }
        self.stmt_stack.extend(cls.body.iter().rev());
    }

    /// Visit branching/loop/with/try/match statements, pushing body statements onto `self.stmt_stack`.
    fn visit_control_stmt<D>(&mut self, stmt: &'ast Stmt)
    where
        D: AnnotationDialect,
    {
        match stmt {
            Stmt::If(stmt_if) => {
                D::on_value_expr(&stmt_if.test, self);
                for clause in stmt_if.elif_else_clauses.iter().rev() {
                    self.stmt_stack.extend(clause.body.iter().rev());
                    if let Some(test) = &clause.test {
                        D::on_value_expr(test, self);
                    }
                }
                self.stmt_stack.extend(stmt_if.body.iter().rev());
            }
            Stmt::For(stmt_for) => {
                D::on_value_expr(&stmt_for.iter, self);
                self.stmt_stack.extend(stmt_for.orelse.iter().rev());
                self.stmt_stack.extend(stmt_for.body.iter().rev());
            }
            Stmt::While(stmt_while) => {
                D::on_value_expr(&stmt_while.test, self);
                self.stmt_stack.extend(stmt_while.orelse.iter().rev());
                self.stmt_stack.extend(stmt_while.body.iter().rev());
            }
            Stmt::With(stmt_with) => {
                for item in &stmt_with.items {
                    D::on_value_expr(&item.context_expr, self);
                }
                self.stmt_stack.extend(stmt_with.body.iter().rev());
            }
            Stmt::Try(stmt_try) => {
                self.stmt_stack.extend(stmt_try.finalbody.iter().rev());
                self.stmt_stack.extend(stmt_try.orelse.iter().rev());
                for handler in stmt_try.handlers.iter().rev() {
                    let ExceptHandler::ExceptHandler(except_handler) = handler;
                    self.stmt_stack.extend(except_handler.body.iter().rev());
                }
                self.stmt_stack.extend(stmt_try.body.iter().rev());
            }
            Stmt::Match(stmt_match) => {
                D::on_value_expr(&stmt_match.subject, self);
                for case in stmt_match.cases.iter().rev() {
                    self.stmt_stack.extend(case.body.iter().rev());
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

    /// Visit PEP 695 type-parameter bounds and defaults.
    fn visit_type_params(&mut self, tp: &TypeParams) {
        for param in &tp.type_params {
            match param {
                TypeParam::TypeVar(tv) => {
                    if let Some(bound) = &tv.bound {
                        visit_ann_expr(
                            bound,
                            self.source,
                            AnnotationOrigin::Main,
                            OuterSpan::Direct,
                            NestingDepth(0),
                            &mut self.out,
                        );
                    }
                    if let Some(default) = &tv.default {
                        visit_ann_expr(
                            default,
                            self.source,
                            AnnotationOrigin::Main,
                            OuterSpan::Direct,
                            NestingDepth(0),
                            &mut self.out,
                        );
                    }
                }
                TypeParam::TypeVarTuple(tvt) => {
                    if let Some(default) = &tvt.default {
                        visit_ann_expr(
                            default,
                            self.source,
                            AnnotationOrigin::Main,
                            OuterSpan::Direct,
                            NestingDepth(0),
                            &mut self.out,
                        );
                    }
                }
                TypeParam::ParamSpec(ps) => {
                    if let Some(default) = &ps.default {
                        visit_ann_expr(
                            default,
                            self.source,
                            AnnotationOrigin::Main,
                            OuterSpan::Direct,
                            NestingDepth(0),
                            &mut self.out,
                        );
                    }
                }
            }
        }
    }

    /// Visit parameter annotations and default value expressions.
    fn visit_params<D>(&mut self, params: &'ast Parameters)
    where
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
                    self.source,
                    AnnotationOrigin::Main,
                    OuterSpan::Direct,
                    NestingDepth(0),
                    &mut self.out,
                );
            }
            if let Some(def) = &param.default {
                D::on_value_expr(def, self);
            }
        }
        if let Some(va) = &params.vararg
            && let Some(ann) = &va.annotation
        {
            visit_ann_expr(
                ann,
                self.source,
                AnnotationOrigin::Main,
                OuterSpan::Direct,
                NestingDepth(0),
                &mut self.out,
            );
        }
        if let Some(ka) = &params.kwarg
            && let Some(ann) = &ka.annotation
        {
            visit_ann_expr(
                ann,
                self.source,
                AnnotationOrigin::Main,
                OuterSpan::Direct,
                NestingDepth(0),
                &mut self.out,
            );
        }
    }
}
