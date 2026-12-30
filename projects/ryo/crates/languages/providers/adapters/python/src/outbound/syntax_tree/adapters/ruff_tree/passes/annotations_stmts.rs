//! Unified iterative statement and value-expression traversal for PEP 484 stringized annotation discovery.

use super::super::constants::{
    SEMANTIC_AUX_SOFT_CAP, TYPE_CARRIER_SUBSCRIPTS, TYPING_ANNOTATED, TYPING_LITERAL,
    TYPING_TYPE_ALIAS,
};
use super::annotations_parse::{
    self, AnnWalkItem, AnnotationCollector, AnnotationDialect, TrailingName,
};
use ruff_python_ast::{
    ExceptHandler, Expr, ExprSubscript, Mod, Parameters, Stmt, StmtAnnAssign, StmtClassDef,
    StmtFunctionDef, TypeParam, TypeParams,
};

impl<'ast> AnnotationCollector<'ast, '_> {
    /// Iteratively walk a module or expression looking for annotation positions and typing helper calls.
    pub(super) fn visit_module(&mut self, module: &'ast Mod) {
        self.walk_stack.clear();
        if self.walk_stack.capacity() > SEMANTIC_AUX_SOFT_CAP {
            self.walk_stack.shrink_to(SEMANTIC_AUX_SOFT_CAP);
        }
        match module {
            Mod::Module(body) => {
                self.walk_stack.reserve(body.body.len());
                self.walk_stack
                    .extend(body.body.iter().rev().map(AnnWalkItem::Stmt));
            }
            Mod::Expression(expr) => {
                self.queue_value_expr(&expr.body);
            }
        }
        while let Some(item) = self.walk_stack.pop() {
            match item {
                AnnWalkItem::Stmt(stmt) => match stmt {
                    Stmt::FunctionDef(func) => self.visit_function_stmt(func),
                    Stmt::ClassDef(cls) => self.visit_class_stmt(cls),
                    Stmt::AnnAssign(ann) => {
                        self.visit_main_ann(&ann.annotation);
                        if let Some(val) = &ann.value {
                            self.on_ann_assign_value(ann, val);
                        }
                    }
                    Stmt::TypeAlias(alias) => {
                        if let Some(tp) = &alias.type_params {
                            self.visit_type_params(tp);
                        }
                        self.visit_main_ann(&alias.value);
                    }
                    Stmt::If(_)
                    | Stmt::For(_)
                    | Stmt::While(_)
                    | Stmt::With(_)
                    | Stmt::Try(_)
                    | Stmt::Match(_) => self.visit_control_stmt(stmt),
                    Stmt::Assign(assign) => self.queue_value_expr(&assign.value),
                    Stmt::AugAssign(assign) => self.queue_value_expr(&assign.value),
                    Stmt::Return(ret) => {
                        if let Some(val) = &ret.value {
                            self.queue_value_expr(val);
                        }
                    }
                    Stmt::Expr(expr) => self.queue_value_expr(&expr.value),
                    Stmt::Assert(stmt_assert) => self.queue_value_expr(&stmt_assert.test),
                    Stmt::Raise(stmt_raise) => {
                        if let Some(exc) = &stmt_raise.exc {
                            self.queue_value_expr(exc);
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
                },
                AnnWalkItem::ValueExpr(expr) => self.step_value_expr(expr),
            }
        }
    }

    /// Handle the value expression of an annotated assignment (`x: T = val`).
    fn on_ann_assign_value(&mut self, ann: &'ast StmtAnnAssign, val: &'ast Expr) {
        if self.dialect == AnnotationDialect::Stub
            && matches!(
                annotations_parse::trailing_name(&ann.annotation),
                TrailingName::Named(name) if name.0 == TYPING_TYPE_ALIAS
            )
        {
            self.visit_main_ann(val);
        }
        self.queue_value_expr(val);
    }

    /// Inspect one value expression and queue its child value expressions onto `self.walk_stack`.
    fn step_value_expr(&mut self, expr: &'ast Expr) {
        match expr {
            Expr::Call(call) => {
                self.visit_typing_call(call);
                self.walk_stack.extend(
                    call.arguments
                        .keywords
                        .iter()
                        .rev()
                        .map(|kw| AnnWalkItem::ValueExpr(&kw.value)),
                );
                self.walk_stack
                    .extend(call.arguments.args.iter().rev().map(AnnWalkItem::ValueExpr));
                self.walk_stack.push(AnnWalkItem::ValueExpr(&call.func));
            }
            Expr::Named(named) => self.walk_stack.push(AnnWalkItem::ValueExpr(&named.value)),
            Expr::BinOp(bin) => {
                self.walk_stack.push(AnnWalkItem::ValueExpr(&bin.right));
                self.walk_stack.push(AnnWalkItem::ValueExpr(&bin.left));
            }
            Expr::UnaryOp(unary) => self.walk_stack.push(AnnWalkItem::ValueExpr(&unary.operand)),
            Expr::BoolOp(bool_op) => self
                .walk_stack
                .extend(bool_op.values.iter().rev().map(AnnWalkItem::ValueExpr)),
            Expr::If(if_expr) => {
                self.walk_stack
                    .push(AnnWalkItem::ValueExpr(&if_expr.orelse));
                self.walk_stack.push(AnnWalkItem::ValueExpr(&if_expr.body));
                self.walk_stack.push(AnnWalkItem::ValueExpr(&if_expr.test));
            }
            Expr::Lambda(lam) => self.walk_stack.push(AnnWalkItem::ValueExpr(&lam.body)),
            Expr::Tuple(tup) => self
                .walk_stack
                .extend(tup.elts.iter().rev().map(AnnWalkItem::ValueExpr)),
            Expr::List(list) => self
                .walk_stack
                .extend(list.elts.iter().rev().map(AnnWalkItem::ValueExpr)),
            Expr::Set(set_expr) => self
                .walk_stack
                .extend(set_expr.elts.iter().rev().map(AnnWalkItem::ValueExpr)),
            Expr::Dict(dict) => {
                self.walk_stack
                    .extend(dict.items.iter().rev().flat_map(|item| {
                        core::iter::once(&item.value)
                            .chain(item.key.as_ref())
                            .map(AnnWalkItem::ValueExpr)
                    }));
            }
            Expr::Await(await_expr) => self
                .walk_stack
                .push(AnnWalkItem::ValueExpr(&await_expr.value)),
            Expr::Yield(yield_expr) => {
                if let Some(val) = &yield_expr.value {
                    self.walk_stack.push(AnnWalkItem::ValueExpr(val));
                }
            }
            Expr::YieldFrom(yield_from) => self
                .walk_stack
                .push(AnnWalkItem::ValueExpr(&yield_from.value)),
            Expr::Attribute(attr) => self.walk_stack.push(AnnWalkItem::ValueExpr(&attr.value)),
            Expr::Subscript(sub) => match self.dialect {
                AnnotationDialect::ModulePlain => {}
                AnnotationDialect::ModuleTypingCall => {
                    self.walk_stack.push(AnnWalkItem::ValueExpr(&sub.slice));
                    self.walk_stack.push(AnnWalkItem::ValueExpr(&sub.value));
                }
                AnnotationDialect::Stub => self.push_stub_subscript(sub),
            },
            Expr::Starred(starred) => self.walk_stack.push(AnnWalkItem::ValueExpr(&starred.value)),
            Expr::Compare(cmp) => self
                .walk_stack
                .extend(cmp.operands.iter().rev().map(AnnWalkItem::ValueExpr)),
            Expr::ListComp(comp) => self.walk_stack.push(AnnWalkItem::ValueExpr(&comp.elt)),
            Expr::SetComp(comp) => self.walk_stack.push(AnnWalkItem::ValueExpr(&comp.elt)),
            Expr::Generator(comp) => self.walk_stack.push(AnnWalkItem::ValueExpr(&comp.elt)),
            Expr::DictComp(comp) => {
                self.walk_stack.push(AnnWalkItem::ValueExpr(&comp.value));
                if let Some(key) = &comp.key {
                    self.walk_stack.push(AnnWalkItem::ValueExpr(key));
                }
            }
            Expr::Name(_)
            | Expr::FString(_)
            | Expr::TString(_)
            | Expr::StringLiteral(_)
            | Expr::BytesLiteral(_)
            | Expr::NumberLiteral(_)
            | Expr::BooleanLiteral(_)
            | Expr::NoneLiteral(_)
            | Expr::EllipsisLiteral(_)
            | Expr::Slice(_)
            | Expr::IpyEscapeCommand(_) => {}
        }
    }

    /// Queue value-expression children of a subscript in `.pyi` stubs, parsing type-carrier slices as annotations.
    fn push_stub_subscript(&mut self, sub: &'ast ExprSubscript) {
        let TrailingName::Named(head) = annotations_parse::trailing_name(&sub.value) else {
            self.walk_stack.push(AnnWalkItem::ValueExpr(&sub.slice));
            self.walk_stack.push(AnnWalkItem::ValueExpr(&sub.value));
            return;
        };
        if head.0 == TYPING_ANNOTATED {
            if let Expr::Tuple(tup) = sub.slice.as_ref() {
                if let Some(first) = tup.elts.first() {
                    self.visit_main_ann(first);
                }
                self.walk_stack
                    .extend(tup.elts.iter().skip(1).rev().map(AnnWalkItem::ValueExpr));
            } else {
                self.visit_main_ann(&sub.slice);
            }
            self.walk_stack.push(AnnWalkItem::ValueExpr(&sub.value));
            return;
        }
        if head.0 != TYPING_LITERAL && TYPE_CARRIER_SUBSCRIPTS.binary_search(&head.0).is_ok() {
            self.visit_main_ann(&sub.slice);
            self.walk_stack.push(AnnWalkItem::ValueExpr(&sub.value));
            return;
        }
        self.walk_stack.push(AnnWalkItem::ValueExpr(&sub.slice));
        self.walk_stack.push(AnnWalkItem::ValueExpr(&sub.value));
    }

    /// Visit a function definition for parameter/return annotations, decorators, and queued body statements.
    fn visit_function_stmt(&mut self, func: &'ast StmtFunctionDef) {
        if let Some(tp) = &func.type_params {
            self.visit_type_params(tp);
        }
        if let Some(ret) = &func.returns {
            self.visit_main_ann(ret);
        }
        self.walk_stack
            .extend(func.body.iter().rev().map(AnnWalkItem::Stmt));
        for dec in func.decorator_list.iter().rev() {
            self.queue_value_expr(&dec.expression);
        }
        self.visit_params(&func.parameters);
    }

    /// Visit a class definition for type parameters, decorators, bases, and queued body statements.
    fn visit_class_stmt(&mut self, cls: &'ast StmtClassDef) {
        if let Some(tp) = &cls.type_params {
            self.visit_type_params(tp);
        }
        self.walk_stack
            .extend(cls.body.iter().rev().map(AnnWalkItem::Stmt));
        if let Some(args) = &cls.arguments {
            for kw in args.keywords.iter().rev() {
                self.queue_value_expr(&kw.value);
            }
            for arg in args.args.iter().rev() {
                self.queue_value_expr(arg);
            }
        }
        for dec in cls.decorator_list.iter().rev() {
            self.queue_value_expr(&dec.expression);
        }
    }

    /// Visit branching/loop/with/try/match statements, pushing body statements and expressions onto `self.walk_stack`.
    fn visit_control_stmt(&mut self, stmt: &'ast Stmt) {
        match stmt {
            Stmt::If(stmt_if) => {
                for clause in stmt_if.elif_else_clauses.iter().rev() {
                    self.walk_stack
                        .extend(clause.body.iter().rev().map(AnnWalkItem::Stmt));
                    if let Some(test) = &clause.test {
                        self.queue_value_expr(test);
                    }
                }
                self.walk_stack
                    .extend(stmt_if.body.iter().rev().map(AnnWalkItem::Stmt));
                self.queue_value_expr(&stmt_if.test);
            }
            Stmt::For(stmt_for) => {
                self.walk_stack
                    .extend(stmt_for.orelse.iter().rev().map(AnnWalkItem::Stmt));
                self.walk_stack
                    .extend(stmt_for.body.iter().rev().map(AnnWalkItem::Stmt));
                self.queue_value_expr(&stmt_for.iter);
            }
            Stmt::While(stmt_while) => {
                self.walk_stack
                    .extend(stmt_while.orelse.iter().rev().map(AnnWalkItem::Stmt));
                self.walk_stack
                    .extend(stmt_while.body.iter().rev().map(AnnWalkItem::Stmt));
                self.queue_value_expr(&stmt_while.test);
            }
            Stmt::With(stmt_with) => {
                self.walk_stack
                    .extend(stmt_with.body.iter().rev().map(AnnWalkItem::Stmt));
                for item in stmt_with.items.iter().rev() {
                    self.queue_value_expr(&item.context_expr);
                }
            }
            Stmt::Try(stmt_try) => {
                self.walk_stack
                    .extend(stmt_try.finalbody.iter().rev().map(AnnWalkItem::Stmt));
                self.walk_stack
                    .extend(stmt_try.orelse.iter().rev().map(AnnWalkItem::Stmt));
                for handler in stmt_try.handlers.iter().rev() {
                    let ExceptHandler::ExceptHandler(except_handler) = handler;
                    self.walk_stack
                        .extend(except_handler.body.iter().rev().map(AnnWalkItem::Stmt));
                }
                self.walk_stack
                    .extend(stmt_try.body.iter().rev().map(AnnWalkItem::Stmt));
            }
            Stmt::Match(stmt_match) => {
                for case in stmt_match.cases.iter().rev() {
                    self.walk_stack
                        .extend(case.body.iter().rev().map(AnnWalkItem::Stmt));
                }
                self.queue_value_expr(&stmt_match.subject);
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
                        self.visit_main_ann(bound);
                    }
                    if let Some(default) = &tv.default {
                        self.visit_main_ann(default);
                    }
                }
                TypeParam::TypeVarTuple(tvt) => {
                    if let Some(default) = &tvt.default {
                        self.visit_main_ann(default);
                    }
                }
                TypeParam::ParamSpec(ps) => {
                    if let Some(default) = &ps.default {
                        self.visit_main_ann(default);
                    }
                }
            }
        }
    }

    /// Visit parameter annotations and queue default value expressions.
    fn visit_params(&mut self, params: &'ast Parameters) {
        for param in params
            .posonlyargs
            .iter()
            .chain(&params.args)
            .chain(&params.kwonlyargs)
        {
            if let Some(ann) = &param.parameter.annotation {
                self.visit_main_ann(ann);
            }
            if let Some(def) = &param.default {
                self.queue_value_expr(def);
            }
        }
        if let Some(va) = &params.vararg
            && let Some(ann) = &va.annotation
        {
            self.visit_main_ann(ann);
        }
        if let Some(ka) = &params.kwarg
            && let Some(ann) = &ka.annotation
        {
            self.visit_main_ann(ann);
        }
    }
}
