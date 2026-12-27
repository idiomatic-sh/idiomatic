//! Pure `CPython` symtable and compile-time syntax validation pass over `ruff_python_ast::Mod`.
//!
//! Emits non-fatal compile-time `SyntaxError` spans for AST-valid Python modules that violate
//! `CPython` symbol-table or compiler invariants (duplicate parameters/keywords, bare starred
//! targets, module-level `nonlocal`, `global`/`nonlocal` conflicts, annotated or parameter
//! `global`/`nonlocal`, comprehension/type-param/postponed-annotation walrus targets, lazy
//! `__future__` imports, and mismatched `match` OR-pattern bindings).

mod expr;

use super::super::constants::FUTURE_MODULE;
use super::super::schemas;
use super::symtable_decls::{self, BlockKind, ScopeDecls};
use ruff_python_ast::{
    ExceptHandler, Expr, MatchCase, Mod, Parameters, Pattern, Stmt, StmtClassDef, StmtFunctionDef,
    TypeParam, TypeParams,
};
use ruff_text_size::{Ranged as _, TextRange};
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_language::{ByteSpan, Flag};
use std::borrow::Cow;

/// Reason a walrus (`:=`) expression is disallowed in the current AST subtree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WalrusRule {
    /// Walrus expressions are allowed (subject to enclosing comprehension target checks).
    Allowed,
    /// Inside a postponed annotation (`from __future__ import annotations`) or PEP 695 type param/alias.
    Forbidden,
}

/// Reusable binding-set stacks for iterative `match` pattern validation.
struct PatternBindings {
    /// Active stack of bound identifier sets for enclosing `MatchOr` branches.
    names_stack: Vec<FxHashSet<String>>,
    /// Recycled empty sets reused across `match` cases and `MatchOr` branches.
    free_sets: Vec<FxHashSet<String>>,
}

impl PatternBindings {
    /// Construct empty pattern binding stacks.
    const fn new() -> Self {
        Self {
            names_stack: Vec::new(),
            free_sets: Vec::new(),
        }
    }

    /// Push a fresh or recycled binding set onto `names_stack`.
    fn enter_alt(&mut self) {
        let mut set = match self.free_sets.pop() {
            Some(recycled) => recycled,
            None => FxHashSet::with_hasher(FxBuildHasher),
        };
        set.clear();
        self.names_stack.push(set);
    }

    /// Pop and recycle the root binding set when leaving a `match` case pattern.
    fn exit_root(&mut self) {
        if let Some(mut set) = self.names_stack.pop() {
            set.clear();
            self.free_sets.push(set);
        }
    }

    /// Record one NFKC-normalized bound identifier into the active alternative's set.
    fn bind_ident(&mut self, raw: &str) {
        if let Some(top) = self.names_stack.last_mut() {
            top.extend(core::iter::once(schemas::nfkc_ident(raw).into_owned()));
        }
    }

    /// Compare all `alt_count` alternative sets, merge them into the enclosing set, and report mismatch.
    fn finish_or(&mut self, alt_count: usize) -> Flag {
        let start = self.names_stack.len().saturating_sub(alt_count);
        let mut mismatch = Flag::Lowered;
        if let Some(alts) = self.names_stack.get(start..)
            && let Some((first, rest)) = alts.split_first()
        {
            for other in rest {
                if other != first {
                    mismatch = Flag::Raised;
                    break;
                }
            }
        }
        if start > 0 {
            let (parents, alts) = self.names_stack.split_at_mut(start);
            if let Some(parent) = parents.last_mut() {
                for set in alts {
                    parent.extend(set.drain());
                }
            }
        }
        for mut set in self.names_stack.drain(start..) {
            set.clear();
            self.free_sets.push(set);
        }
        mismatch
    }
}

/// Function parameter list attached to a lexical scope for `global`/`nonlocal` checks.
#[derive(Clone, Copy)]
enum ScopeParams<'a> {
    /// Module or class scope without function parameters.
    None,
    /// Function scope carrying its AST parameter list.
    Function(&'a Parameters),
}

/// Explicit heap worklist item driving iterative statement, lexical-scope, and pattern validation.
enum SymStmtWork<'a> {
    /// Validate one Python statement in the active scope.
    Stmt(&'a Stmt),
    /// Validate a nested scope (`Function` or `Class`) with isolated comprehension/walrus frames.
    EnterScope {
        /// Body statements of the nested scope.
        body: &'a [Stmt],
        /// Lexical block classification.
        block: BlockKind,
        /// Function parameter list (empty for `Module`/`Class`).
        params: ScopeParams<'a>,
    },
    /// Restore enclosing comprehension targets and walrus rule after leaving a nested scope.
    RestoreScope {
        /// Saved comprehension target stack.
        comp_targets: Vec<FxHashSet<String>>,
        /// Saved walrus legality rule.
        walrus: WalrusRule,
    },
    /// Check an optional `elif` test, `except` type, or `match` guard expression.
    CheckExpr(&'a Expr),
    /// Check a `match` case pattern and optional guard before its case body.
    CheckMatchCase(&'a MatchCase),
    /// Validate one nested `match` `Pattern` node.
    VisitPattern(&'a Pattern),
    /// Record one bound identifier name into the active pattern alternative's binding set.
    BindPatIdent(&'a str),
    /// Push a fresh binding set onto `pat_bindings` for the next `MatchOr` branch.
    EnterPatAlt,
    /// Compare all `alt_count` alternative sets and merge them into the enclosing set.
    FinishPatOr {
        /// Span of the `MatchOr` node for mismatch diagnostics.
        range: TextRange,
        /// Number of alternative branches pushed on `names_stack`.
        alt_count: usize,
    },
    /// Pop and recycle the root binding set for a completed `match` case pattern.
    ExitPatRoot,
}

/// Owned LIFO worklist stack for iterative statement and pattern validation.
struct StmtWorklist<'a>(Vec<SymStmtWork<'a>>);

impl<'a> StmtWorklist<'a> {
    /// Queue a slice of statements in reverse LIFO order.
    fn push_stmts(&mut self, stmts: &'a [Stmt]) {
        self.0.extend(stmts.iter().rev().map(SymStmtWork::Stmt));
    }

    /// Queue every branch of a `MatchOr` pattern in reverse order, each preceded by `EnterPatAlt`.
    fn push_or_pattern_alts(&mut self, patterns: &'a [Pattern]) {
        for item in patterns.iter().rev() {
            self.0.push(SymStmtWork::VisitPattern(item));
            self.0.push(SymStmtWork::EnterPatAlt);
        }
    }
}

/// Collect pure `CPython` symtable and compile-time syntax diagnostics into `out`.
pub(in super::super) fn collect(module: &Mod, out: &mut Vec<ByteSpan>) {
    match module {
        Mod::Module(mod_body) => {
            let mut checker = SymtableChecker::new(
                symtable_decls::module_has_future_annotations(&mod_body.body),
                out,
            );
            checker.check_scope_decls(&mod_body.body, BlockKind::Module, ScopeParams::None);
            let mut work = StmtWorklist(Vec::with_capacity(mod_body.body.len()));
            work.push_stmts(&mod_body.body);
            while let Some(item) = work.0.pop() {
                match item {
                    SymStmtWork::Stmt(stmt) => match stmt {
                        Stmt::FunctionDef(func) => checker.queue_function_def(func, &mut work),
                        Stmt::ClassDef(cls) => checker.queue_class_def(cls, &mut work),
                        Stmt::For(_)
                        | Stmt::While(_)
                        | Stmt::If(_)
                        | Stmt::With(_)
                        | Stmt::Match(_)
                        | Stmt::Try(_) => checker.queue_control_stmt(stmt, &mut work),
                        other @ (Stmt::Return(_)
                        | Stmt::Delete(_)
                        | Stmt::TypeAlias(_)
                        | Stmt::Assign(_)
                        | Stmt::AugAssign(_)
                        | Stmt::AnnAssign(_)
                        | Stmt::Raise(_)
                        | Stmt::Assert(_)
                        | Stmt::Import(_)
                        | Stmt::ImportFrom(_)
                        | Stmt::Global(_)
                        | Stmt::Nonlocal(_)
                        | Stmt::Expr(_)
                        | Stmt::Pass(_)
                        | Stmt::Break(_)
                        | Stmt::Continue(_)
                        | Stmt::IpyEscapeCommand(_)) => checker.step_simple_stmt(other),
                    },
                    SymStmtWork::EnterScope {
                        body,
                        block,
                        params,
                    } => {
                        let saved_comps = std::mem::take(&mut checker.comp_targets);
                        let saved_walrus = checker.walrus;
                        checker.walrus = WalrusRule::Allowed;
                        checker.check_scope_decls(body, block, params);
                        work.0.push(SymStmtWork::RestoreScope {
                            comp_targets: saved_comps,
                            walrus: saved_walrus,
                        });
                        work.push_stmts(body);
                    }
                    SymStmtWork::RestoreScope {
                        comp_targets,
                        walrus,
                    } => {
                        checker.comp_targets = comp_targets;
                        checker.walrus = walrus;
                    }
                    SymStmtWork::CheckExpr(target) => expr::check_expr(&mut checker, target),
                    SymStmtWork::CheckMatchCase(case) => {
                        if let Some(guard_expr) = &case.guard {
                            work.0.push(SymStmtWork::CheckExpr(guard_expr));
                        }
                        work.0.push(SymStmtWork::ExitPatRoot);
                        work.0.push(SymStmtWork::VisitPattern(&case.pattern));
                        checker.pat_bindings.enter_alt();
                    }
                    SymStmtWork::VisitPattern(pat) => checker.step_pattern(pat, &mut work),
                    SymStmtWork::BindPatIdent(raw) => checker.pat_bindings.bind_ident(raw),
                    SymStmtWork::EnterPatAlt => checker.pat_bindings.enter_alt(),
                    SymStmtWork::FinishPatOr { range, alt_count } => {
                        if checker.pat_bindings.finish_or(alt_count) == Flag::Raised {
                            checker.out.push(symtable_decls::span_of(range));
                        }
                    }
                    SymStmtWork::ExitPatRoot => checker.pat_bindings.exit_root(),
                }
            }
        }
        Mod::Expression(expr_mod) => {
            let mut checker = SymtableChecker::new(Flag::Lowered, out);
            expr::check_expr(&mut checker, &expr_mod.body);
        }
    }
}

/// Check `global` and `nonlocal` declarations against function parameters without per-function sets.
fn check_param_decl_conflicts<'ast>(
    decls: &ScopeDecls<'ast>,
    params: &'ast Parameters,
    globals: &FxHashSet<&str>,
    ident_seen: &mut FxHashSet<Cow<'ast, str>>,
    out: &mut Vec<ByteSpan>,
) {
    let param_count = expr::parameter_count(params);
    if param_count == 0 {
        return;
    }
    if param_count <= expr::SMALL_IDENT_SCAN_LIMIT {
        for (name, range) in &decls.global_occurrences {
            if expr::params_contain_nfkc(params, name.as_ref()) == Flag::Raised {
                out.push(symtable_decls::span_of(*range));
            }
        }
        for (name, range) in &decls.nonlocal_occurrences {
            if expr::params_contain_nfkc(params, name.as_ref()) == Flag::Raised
                && symtable_decls::has_name(globals, name.as_ref()) == Flag::Lowered
            {
                out.push(symtable_decls::span_of(*range));
            }
        }
    } else {
        ident_seen.clear();
        expr::collect_param_nfkc_names(params, ident_seen);
        for (name, range) in &decls.global_occurrences {
            if symtable_decls::has_name(ident_seen, name.as_ref()) == Flag::Raised {
                out.push(symtable_decls::span_of(*range));
            }
        }
        for (name, range) in &decls.nonlocal_occurrences {
            if symtable_decls::has_name(ident_seen, name.as_ref()) == Flag::Raised
                && symtable_decls::has_name(globals, name.as_ref()) == Flag::Lowered
            {
                out.push(symtable_decls::span_of(*range));
            }
        }
    }
}

/// Stateful iterative AST walker verifying `CPython` symtable and compile-time constraints.
struct SymtableChecker<'ast, 'out> {
    /// Whether module-prologue `from __future__ import annotations` is active.
    future_annotations: Flag,
    /// Active comprehension iteration variable name sets from enclosing comprehensions.
    comp_targets: Vec<FxHashSet<String>>,
    /// Active walrus expression legality for the current subtree.
    walrus: WalrusRule,
    /// Reusable binding stacks for iterative `match` pattern validation.
    pat_bindings: PatternBindings,
    /// Reusable LIFO expression worklist stack shared across the entire file.
    expr_stack: Vec<expr::ExprCheckWork<'ast>>,
    /// Reusable NFKC identifier set for large (`> 8`) keyword and parameter checks.
    ident_seen: FxHashSet<Cow<'ast, str>>,
    /// Reusable same-scope declaration collector cleared before each scope check.
    scope_decls: ScopeDecls<'ast>,
    /// Reusable statement traversal stack for `ScopeDecls::collect`.
    decls_stack: Vec<&'ast Stmt>,
    /// Destination buffer for emitted diagnostic spans.
    out: &'out mut Vec<ByteSpan>,
}

impl<'ast, 'out> SymtableChecker<'ast, 'out> {
    /// Construct a fresh per-file symtable checker with empty reusable scratch buffers.
    fn new(future_annotations: Flag, out: &'out mut Vec<ByteSpan>) -> Self {
        Self {
            future_annotations,
            comp_targets: Vec::new(),
            walrus: WalrusRule::Allowed,
            pat_bindings: PatternBindings::new(),
            expr_stack: Vec::new(),
            ident_seen: FxHashSet::with_hasher(FxBuildHasher),
            scope_decls: ScopeDecls::empty(),
            decls_stack: Vec::new(),
            out,
        }
    }

    /// Validate all `global`/`nonlocal`/annotated declaration conflicts inside one scope body.
    fn check_scope_decls(
        &mut self,
        body: &'ast [Stmt],
        block: BlockKind,
        params: ScopeParams<'ast>,
    ) {
        self.scope_decls.clear();
        self.scope_decls
            .collect(body, block, &mut self.decls_stack, self.out);
        if self.scope_decls.global_occurrences.is_empty()
            && self.scope_decls.nonlocal_occurrences.is_empty()
        {
            return;
        }
        let globals: FxHashSet<&str> = self
            .scope_decls
            .global_occurrences
            .iter()
            .map(|(name, _)| name.as_ref())
            .collect();
        let nonlocals: FxHashSet<&str> = self
            .scope_decls
            .nonlocal_occurrences
            .iter()
            .map(|(name, _)| name.as_ref())
            .collect();

        if block != BlockKind::Module {
            for (name, range) in &self.scope_decls.nonlocal_occurrences {
                if symtable_decls::has_name(&globals, name.as_ref()) == Flag::Raised {
                    self.out.push(symtable_decls::span_of(*range));
                }
            }
            for (name, range) in &self.scope_decls.annotated_targets {
                if symtable_decls::has_name(&globals, name.as_ref()) == Flag::Raised
                    || symtable_decls::has_name(&nonlocals, name.as_ref()) == Flag::Raised
                {
                    self.out.push(symtable_decls::span_of(*range));
                }
            }
        }

        if let ScopeParams::Function(fn_params) = params {
            check_param_decl_conflicts(
                &self.scope_decls,
                fn_params,
                &globals,
                &mut self.ident_seen,
                self.out,
            );
        }
    }

    /// Validate one non-control, non-scope-defining statement.
    fn step_simple_stmt(&mut self, stmt: &'ast Stmt) {
        match stmt {
            Stmt::ImportFrom(imp) => {
                if imp.is_lazy && imp.level == 0 && imp.module.as_deref() == Some(FUTURE_MODULE) {
                    self.out.push(symtable_decls::span_of(imp.range()));
                }
            }
            Stmt::Assign(asg) => {
                for target in &asg.targets {
                    self.check_bare_starred(target);
                    expr::check_expr(self, target);
                }
                expr::check_expr(self, &asg.value);
            }
            Stmt::AnnAssign(ann) => {
                expr::check_expr(self, &ann.target);
                expr::check_annotation(self, &ann.annotation);
                if let Some(val) = &ann.value {
                    expr::check_expr(self, val);
                }
            }
            Stmt::AugAssign(aug) => {
                expr::check_expr(self, &aug.target);
                expr::check_expr(self, &aug.value);
            }
            Stmt::TypeAlias(alias) => {
                if let Some(tp) = &alias.type_params {
                    self.check_type_params(tp);
                }
                expr::check_expr_with_walrus(self, &alias.value, WalrusRule::Forbidden);
            }
            Stmt::Return(ret) => {
                if let Some(val) = &ret.value {
                    expr::check_expr(self, val);
                }
            }
            Stmt::Delete(del) => {
                for target in &del.targets {
                    expr::check_expr(self, target);
                }
            }
            Stmt::Raise(raise) => {
                if let Some(exc) = &raise.exc {
                    expr::check_expr(self, exc);
                }
                if let Some(cause) = &raise.cause {
                    expr::check_expr(self, cause);
                }
            }
            Stmt::Assert(stmt_assert) => {
                expr::check_expr(self, &stmt_assert.test);
                if let Some(msg) = &stmt_assert.msg {
                    expr::check_expr(self, msg);
                }
            }
            Stmt::Expr(expr_stmt) => expr::check_expr(self, &expr_stmt.value),
            Stmt::FunctionDef(_)
            | Stmt::ClassDef(_)
            | Stmt::For(_)
            | Stmt::While(_)
            | Stmt::If(_)
            | Stmt::With(_)
            | Stmt::Match(_)
            | Stmt::Try(_)
            | Stmt::Import(_)
            | Stmt::Global(_)
            | Stmt::Nonlocal(_)
            | Stmt::Pass(_)
            | Stmt::Break(_)
            | Stmt::Continue(_)
            | Stmt::IpyEscapeCommand(_) => {}
        }
    }

    /// Queue branching/loop/with/match/try statement bodies and expressions onto `work`.
    fn queue_control_stmt(&mut self, stmt: &'ast Stmt, work: &mut StmtWorklist<'ast>) {
        if let Stmt::For(stmt_for) = stmt {
            self.check_bare_starred(&stmt_for.target);
            expr::check_expr(self, &stmt_for.target);
            expr::check_expr(self, &stmt_for.iter);
            work.push_stmts(&stmt_for.orelse);
            work.push_stmts(&stmt_for.body);
        } else if let Stmt::While(stmt_while) = stmt {
            expr::check_expr(self, &stmt_while.test);
            work.push_stmts(&stmt_while.orelse);
            work.push_stmts(&stmt_while.body);
        } else if let Stmt::If(stmt_if) = stmt {
            expr::check_expr(self, &stmt_if.test);
            for clause in stmt_if.elif_else_clauses.iter().rev() {
                work.push_stmts(&clause.body);
                if let Some(test) = &clause.test {
                    work.0.push(SymStmtWork::CheckExpr(test));
                }
            }
            work.push_stmts(&stmt_if.body);
        } else if let Stmt::With(stmt_with) = stmt {
            for item in &stmt_with.items {
                expr::check_expr(self, &item.context_expr);
                if let Some(vars) = &item.optional_vars {
                    self.check_bare_starred(vars);
                    expr::check_expr(self, vars);
                }
            }
            work.push_stmts(&stmt_with.body);
        } else if let Stmt::Match(stmt_match) = stmt {
            expr::check_expr(self, &stmt_match.subject);
            for case in stmt_match.cases.iter().rev() {
                work.push_stmts(&case.body);
                work.0.push(SymStmtWork::CheckMatchCase(case));
            }
        } else if let Stmt::Try(stmt_try) = stmt {
            work.push_stmts(&stmt_try.finalbody);
            work.push_stmts(&stmt_try.orelse);
            for handler in stmt_try.handlers.iter().rev() {
                let ExceptHandler::ExceptHandler(except_handler) = handler;
                work.push_stmts(&except_handler.body);
                if let Some(exc_type) = &except_handler.type_ {
                    work.0.push(SymStmtWork::CheckExpr(exc_type));
                }
            }
            work.push_stmts(&stmt_try.body);
        } else {
            // Non-control statements are handled by `step_simple_stmt`.
        }
    }

    /// Validate a function header and queue its body scope onto `work`.
    fn queue_function_def(&mut self, func: &'ast StmtFunctionDef, work: &mut StmtWorklist<'ast>) {
        for dec in &func.decorator_list {
            expr::check_expr(self, &dec.expression);
        }
        if let Some(tp) = &func.type_params {
            self.check_type_params(tp);
        }
        expr::check_parameters(self, &func.parameters);
        if let Some(ret) = &func.returns {
            expr::check_annotation(self, ret);
        }
        work.0.push(SymStmtWork::EnterScope {
            body: &func.body,
            block: BlockKind::Function,
            params: ScopeParams::Function(&func.parameters),
        });
    }

    /// Validate a class header and queue its body scope onto `work`.
    fn queue_class_def(&mut self, cls: &'ast StmtClassDef, work: &mut StmtWorklist<'ast>) {
        for dec in &cls.decorator_list {
            expr::check_expr(self, &dec.expression);
        }
        if let Some(tp) = &cls.type_params {
            self.check_type_params(tp);
        }
        if let Some(args) = &cls.arguments {
            expr::check_arguments(self, args);
        }
        work.0.push(SymStmtWork::EnterScope {
            body: &cls.body,
            block: BlockKind::Class,
            params: ScopeParams::None,
        });
    }

    /// Visit PEP 695 type parameters, forbidding walrus expressions in bounds and defaults.
    fn check_type_params(&mut self, tp: &'ast TypeParams) {
        for param in &tp.type_params {
            match param {
                TypeParam::TypeVar(tv) => {
                    if let Some(bound) = &tv.bound {
                        expr::check_expr_with_walrus(self, bound, WalrusRule::Forbidden);
                    }
                    if let Some(default) = &tv.default {
                        expr::check_expr_with_walrus(self, default, WalrusRule::Forbidden);
                    }
                }
                TypeParam::TypeVarTuple(tvt) => {
                    if let Some(default) = &tvt.default {
                        expr::check_expr_with_walrus(self, default, WalrusRule::Forbidden);
                    }
                }
                TypeParam::ParamSpec(ps) => {
                    if let Some(default) = &ps.default {
                        expr::check_expr_with_walrus(self, default, WalrusRule::Forbidden);
                    }
                }
            }
        }
    }

    /// Emit a diagnostic if `target` is a bare starred expression outside a tuple/list.
    fn check_bare_starred(&mut self, target: &Expr) {
        if matches!(target, Expr::Starred(_)) {
            self.out.push(symtable_decls::span_of(target.range()));
        }
    }

    /// Validate one `match` pattern node and queue its sub-patterns onto `work`.
    fn step_pattern(&mut self, pat: &'ast Pattern, work: &mut StmtWorklist<'ast>) {
        match pat {
            Pattern::MatchValue(node) => expr::check_expr(self, &node.value),
            Pattern::MatchSingleton(_) => {}
            Pattern::MatchSequence(node) => {
                work.0
                    .extend(node.patterns.iter().rev().map(SymStmtWork::VisitPattern));
            }
            Pattern::MatchMapping(node) => {
                for key in &node.keys {
                    expr::check_expr(self, key);
                }
                if let Some(rest) = &node.rest {
                    work.0.push(SymStmtWork::BindPatIdent(rest.as_str()));
                }
                work.0
                    .extend(node.patterns.iter().rev().map(SymStmtWork::VisitPattern));
            }
            Pattern::MatchClass(node) => {
                expr::check_expr(self, &node.cls);
                work.0.extend(
                    node.arguments
                        .keywords
                        .iter()
                        .rev()
                        .map(|kw| SymStmtWork::VisitPattern(&kw.pattern)),
                );
                work.0.extend(
                    node.arguments
                        .patterns
                        .iter()
                        .rev()
                        .map(SymStmtWork::VisitPattern),
                );
            }
            Pattern::MatchStar(node) => {
                if let Some(name) = &node.name {
                    work.0.push(SymStmtWork::BindPatIdent(name.as_str()));
                }
            }
            Pattern::MatchAs(node) => {
                if let Some(name) = &node.name {
                    work.0.push(SymStmtWork::BindPatIdent(name.as_str()));
                }
                if let Some(inner) = &node.pattern {
                    work.0.push(SymStmtWork::VisitPattern(inner));
                }
            }
            Pattern::MatchOr(node) => {
                work.0.push(SymStmtWork::FinishPatOr {
                    range: node.range(),
                    alt_count: node.patterns.len(),
                });
                work.push_or_pattern_alts(&node.patterns);
            }
        }
    }
}
