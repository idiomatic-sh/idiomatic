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
    ExceptHandler, Expr, MatchCase, Mod, Pattern, Stmt, StmtClassDef, StmtFunctionDef, TypeParam,
    TypeParams,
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

/// Collect pure `CPython` symtable and compile-time syntax diagnostics into `out`.
pub(in super::super) fn collect(module: &Mod, out: &mut Vec<ByteSpan>) {
    match module {
        Mod::Module(mod_body) => {
            let mut checker = SymtableChecker {
                future_annotations: symtable_decls::module_has_future_annotations(&mod_body.body),
                comp_targets: Vec::new(),
                walrus: WalrusRule::Allowed,
                out,
            };
            let empty_params = FxHashSet::with_hasher(FxBuildHasher);
            checker.run_scope_worklist(&mod_body.body, BlockKind::Module, &empty_params);
        }
        Mod::Expression(expr_mod) => {
            let mut checker = SymtableChecker {
                future_annotations: Flag::Lowered,
                comp_targets: Vec::new(),
                walrus: WalrusRule::Allowed,
                out,
            };
            expr::check_expr(&mut checker, &expr_mod.body);
        }
    }
}

/// Stateful iterative AST walker verifying `CPython` symtable and compile-time constraints.
struct SymtableChecker<'out> {
    /// Whether module-prologue `from __future__ import annotations` is active.
    future_annotations: Flag,
    /// Active comprehension iteration variable name sets from enclosing comprehensions.
    comp_targets: Vec<FxHashSet<String>>,
    /// Active walrus expression legality for the current subtree.
    walrus: WalrusRule,
    /// Destination buffer for emitted diagnostic spans.
    out: &'out mut Vec<ByteSpan>,
}

/// Explicit heap worklist item driving iterative statement and lexical-scope validation.
enum SymStmtWork<'a> {
    /// Validate one Python statement in the active scope.
    Stmt(&'a Stmt),
    /// Validate a nested scope (`Function` or `Class`) with isolated comprehension/walrus frames.
    EnterScope {
        /// Body statements of the nested scope.
        body: &'a [Stmt],
        /// Lexical block classification.
        block: BlockKind,
        /// Function parameter names (empty for `Module`/`Class`).
        param_names: FxHashSet<Cow<'a, str>>,
    },
    /// Restore enclosing comprehension targets and walrus rule after leaving a nested scope.
    RestoreScope {
        /// Saved comprehension target stack.
        comp_targets: Vec<FxHashSet<String>>,
        /// Saved walrus legality rule.
        walrus: WalrusRule,
    },
    /// Check an optional `elif` test expression before its clause body.
    CheckExpr(&'a Expr),
    /// Check a `match` case pattern and optional guard before its case body.
    CheckMatchCase(&'a MatchCase),
}

/// Queue a slice of statements onto `stack` in reverse LIFO order.
fn push_stmts<'a>(stmts: &'a [Stmt], stack: &mut Vec<SymStmtWork<'a>>) {
    stack.extend(stmts.iter().rev().map(SymStmtWork::Stmt));
}

impl SymtableChecker<'_> {
    /// Validate all `global`/`nonlocal`/annotated declaration conflicts inside one scope body.
    fn check_scope_decls(
        &mut self,
        body: &[Stmt],
        block: BlockKind,
        param_names: &FxHashSet<Cow<'_, str>>,
    ) {
        let mut decls = ScopeDecls::empty();
        symtable_decls::collect_scope_decls(body, block, &mut decls, self.out);
        let globals: FxHashSet<&str> = decls
            .global_occurrences
            .iter()
            .map(|(name, _)| name.as_ref())
            .collect();
        let nonlocals: FxHashSet<&str> = decls
            .nonlocal_occurrences
            .iter()
            .map(|(name, _)| name.as_ref())
            .collect();

        if block != BlockKind::Module {
            for (name, range) in &decls.nonlocal_occurrences {
                if symtable_decls::has_name(&globals, name.as_ref()) == Flag::Raised {
                    self.out.push(symtable_decls::span_of(*range));
                }
            }
            for (name, range) in &decls.annotated_targets {
                if symtable_decls::has_name(&globals, name.as_ref()) == Flag::Raised
                    || symtable_decls::has_name(&nonlocals, name.as_ref()) == Flag::Raised
                {
                    self.out.push(symtable_decls::span_of(*range));
                }
            }
        }

        if block == BlockKind::Function && !param_names.is_empty() {
            for (name, range) in &decls.global_occurrences {
                if symtable_decls::has_name(param_names, name.as_ref()) == Flag::Raised {
                    self.out.push(symtable_decls::span_of(*range));
                }
            }
            for (name, range) in &decls.nonlocal_occurrences {
                if symtable_decls::has_name(param_names, name.as_ref()) == Flag::Raised
                    && symtable_decls::has_name(&globals, name.as_ref()) == Flag::Lowered
                {
                    self.out.push(symtable_decls::span_of(*range));
                }
            }
        }
    }

    /// Iteratively validate `root_body` and all nested scopes with zero native-stack recursion.
    fn run_scope_worklist(
        &mut self,
        root_body: &[Stmt],
        root_block: BlockKind,
        root_params: &FxHashSet<Cow<'_, str>>,
    ) {
        self.check_scope_decls(root_body, root_block, root_params);
        let mut stack = Vec::with_capacity(root_body.len());
        push_stmts(root_body, &mut stack);
        while let Some(work) = stack.pop() {
            match work {
                SymStmtWork::Stmt(stmt) => self.step_stmt(stmt, &mut stack),
                SymStmtWork::EnterScope {
                    body,
                    block,
                    param_names,
                } => {
                    let saved_comps = std::mem::take(&mut self.comp_targets);
                    let saved_walrus = self.walrus;
                    self.walrus = WalrusRule::Allowed;
                    self.check_scope_decls(body, block, &param_names);
                    stack.push(SymStmtWork::RestoreScope {
                        comp_targets: saved_comps,
                        walrus: saved_walrus,
                    });
                    push_stmts(body, &mut stack);
                }
                SymStmtWork::RestoreScope {
                    comp_targets,
                    walrus,
                } => {
                    self.comp_targets = comp_targets;
                    self.walrus = walrus;
                }
                SymStmtWork::CheckExpr(target) => expr::check_expr(self, target),
                SymStmtWork::CheckMatchCase(case) => {
                    let bindings = self.check_pattern(&case.pattern);
                    debug_assert!(bindings.len() < usize::MAX, "pattern bindings collected");
                    if let Some(guard_expr) = &case.guard {
                        expr::check_expr(self, guard_expr);
                    }
                }
            }
        }
    }

    /// Validate one statement and queue nested statement/scope work onto `stack`.
    fn step_stmt<'a>(&mut self, stmt: &'a Stmt, stack: &mut Vec<SymStmtWork<'a>>) {
        match stmt {
            Stmt::FunctionDef(func) => self.queue_function_def(func, stack),
            Stmt::ClassDef(cls) => self.queue_class_def(cls, stack),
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
            Stmt::For(_)
            | Stmt::While(_)
            | Stmt::If(_)
            | Stmt::With(_)
            | Stmt::Match(_)
            | Stmt::Try(_) => self.queue_control_stmt(stmt, stack),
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
            Stmt::Import(_)
            | Stmt::Global(_)
            | Stmt::Nonlocal(_)
            | Stmt::Pass(_)
            | Stmt::Break(_)
            | Stmt::Continue(_)
            | Stmt::IpyEscapeCommand(_) => {}
        }
    }

    /// Queue branching/loop/with/match/try statement bodies and expressions onto `stack`.
    fn queue_control_stmt<'a>(&mut self, stmt: &'a Stmt, stack: &mut Vec<SymStmtWork<'a>>) {
        if let Stmt::For(stmt_for) = stmt {
            self.check_bare_starred(&stmt_for.target);
            expr::check_expr(self, &stmt_for.target);
            expr::check_expr(self, &stmt_for.iter);
            push_stmts(&stmt_for.orelse, stack);
            push_stmts(&stmt_for.body, stack);
        } else if let Stmt::While(stmt_while) = stmt {
            expr::check_expr(self, &stmt_while.test);
            push_stmts(&stmt_while.orelse, stack);
            push_stmts(&stmt_while.body, stack);
        } else if let Stmt::If(stmt_if) = stmt {
            expr::check_expr(self, &stmt_if.test);
            for clause in stmt_if.elif_else_clauses.iter().rev() {
                push_stmts(&clause.body, stack);
                if let Some(test) = &clause.test {
                    stack.push(SymStmtWork::CheckExpr(test));
                }
            }
            push_stmts(&stmt_if.body, stack);
        } else if let Stmt::With(stmt_with) = stmt {
            for item in &stmt_with.items {
                expr::check_expr(self, &item.context_expr);
                if let Some(vars) = &item.optional_vars {
                    self.check_bare_starred(vars);
                    expr::check_expr(self, vars);
                }
            }
            push_stmts(&stmt_with.body, stack);
        } else if let Stmt::Match(stmt_match) = stmt {
            expr::check_expr(self, &stmt_match.subject);
            for case in stmt_match.cases.iter().rev() {
                push_stmts(&case.body, stack);
                stack.push(SymStmtWork::CheckMatchCase(case));
            }
        } else if let Stmt::Try(stmt_try) = stmt {
            push_stmts(&stmt_try.finalbody, stack);
            push_stmts(&stmt_try.orelse, stack);
            for handler in stmt_try.handlers.iter().rev() {
                let ExceptHandler::ExceptHandler(except_handler) = handler;
                push_stmts(&except_handler.body, stack);
                if let Some(exc_type) = &except_handler.type_ {
                    stack.push(SymStmtWork::CheckExpr(exc_type));
                }
            }
            push_stmts(&stmt_try.body, stack);
        } else {
            // Non-control statements are handled by `step_stmt`.
        }
    }

    /// Validate a function header and queue its body scope onto `stack`.
    fn queue_function_def<'a>(
        &mut self,
        func: &'a StmtFunctionDef,
        stack: &mut Vec<SymStmtWork<'a>>,
    ) {
        for dec in &func.decorator_list {
            expr::check_expr(self, &dec.expression);
        }
        if let Some(tp) = &func.type_params {
            self.check_type_params(tp);
        }
        let param_names = expr::check_parameters(self, &func.parameters);
        if let Some(ret) = &func.returns {
            expr::check_annotation(self, ret);
        }
        stack.push(SymStmtWork::EnterScope {
            body: &func.body,
            block: BlockKind::Function,
            param_names,
        });
    }

    /// Validate a class header and queue its body scope onto `stack`.
    fn queue_class_def<'a>(&mut self, cls: &'a StmtClassDef, stack: &mut Vec<SymStmtWork<'a>>) {
        for dec in &cls.decorator_list {
            expr::check_expr(self, &dec.expression);
        }
        if let Some(tp) = &cls.type_params {
            self.check_type_params(tp);
        }
        if let Some(args) = &cls.arguments {
            expr::check_arguments(self, args);
        }
        stack.push(SymStmtWork::EnterScope {
            body: &cls.body,
            block: BlockKind::Class,
            param_names: FxHashSet::with_hasher(FxBuildHasher),
        });
    }

    /// Visit PEP 695 type parameters, forbidding walrus expressions in bounds and defaults.
    fn check_type_params(&mut self, tp: &TypeParams) {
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

    /// Push a fresh or recycled binding set onto `names_stack` for one `MatchOr` branch.
    fn enter_pattern_alt(
        names_stack: &mut Vec<FxHashSet<String>>,
        free_sets: &mut Vec<FxHashSet<String>>,
    ) {
        let mut set = free_sets
            .pop()
            .unwrap_or_else(|| FxHashSet::with_hasher(FxBuildHasher));
        set.clear();
        names_stack.push(set);
    }

    /// Verify all `MatchOr` branch binding sets match and merge them into the parent set.
    fn finish_or_pattern(
        &mut self,
        names_stack: &mut Vec<FxHashSet<String>>,
        free_sets: &mut Vec<FxHashSet<String>>,
        range: TextRange,
        alt_count: usize,
    ) {
        let start = names_stack.len().saturating_sub(alt_count);
        let alt_sets: Vec<FxHashSet<String>> = names_stack.drain(start..).collect();
        if let Some((first, rest)) = alt_sets.split_first() {
            if rest.iter().any(|other| other != first) {
                self.out.push(symtable_decls::span_of(range));
            }
            if let Some(parent) = names_stack.last_mut() {
                for mut set in alt_sets {
                    parent.extend(set.drain());
                    free_sets.push(set);
                }
            }
        }
    }

    /// Iteratively validate a structural `match` pattern and return the NFKC-normalized names it binds.
    fn check_pattern(&mut self, root: &Pattern) -> FxHashSet<String> {
        let mut names_stack: Vec<FxHashSet<String>> = vec![FxHashSet::with_hasher(FxBuildHasher)];
        let mut free_sets: Vec<FxHashSet<String>> = Vec::new();
        let mut work = vec![PatCheckWork::Visit(root)];
        while let Some(step) = work.pop() {
            match step {
                PatCheckWork::EnterAlt => Self::enter_pattern_alt(&mut names_stack, &mut free_sets),
                PatCheckWork::FinishOr { range, alt_count } => {
                    self.finish_or_pattern(&mut names_stack, &mut free_sets, range, alt_count);
                }
                PatCheckWork::BindIdent(raw) => {
                    if let Some(top) = names_stack.last_mut() {
                        top.extend(core::iter::once(schemas::nfkc_ident(raw).into_owned()));
                    }
                }
                PatCheckWork::Visit(pat) => match pat {
                    Pattern::MatchValue(node) => expr::check_expr(self, &node.value),
                    Pattern::MatchSingleton(_) => {}
                    Pattern::MatchSequence(node) => {
                        work.extend(node.patterns.iter().rev().map(PatCheckWork::Visit));
                    }
                    Pattern::MatchMapping(node) => {
                        check_expr_slice(self, &node.keys);
                        if let Some(rest) = &node.rest {
                            work.push(PatCheckWork::BindIdent(rest.as_str()));
                        }
                        work.extend(node.patterns.iter().rev().map(PatCheckWork::Visit));
                    }
                    Pattern::MatchClass(node) => {
                        expr::check_expr(self, &node.cls);
                        work.extend(
                            node.arguments
                                .keywords
                                .iter()
                                .rev()
                                .map(|kw| PatCheckWork::Visit(&kw.pattern)),
                        );
                        work.extend(
                            node.arguments
                                .patterns
                                .iter()
                                .rev()
                                .map(PatCheckWork::Visit),
                        );
                    }
                    Pattern::MatchStar(node) => {
                        if let Some(name) = &node.name {
                            work.push(PatCheckWork::BindIdent(name.as_str()));
                        }
                    }
                    Pattern::MatchAs(node) => {
                        if let Some(name) = &node.name {
                            work.push(PatCheckWork::BindIdent(name.as_str()));
                        }
                        if let Some(inner) = &node.pattern {
                            work.push(PatCheckWork::Visit(inner));
                        }
                    }
                    Pattern::MatchOr(node) => {
                        work.push(PatCheckWork::FinishOr {
                            range: node.range(),
                            alt_count: node.patterns.len(),
                        });
                        push_or_pattern_alts(&node.patterns, &mut work);
                    }
                },
            }
        }
        names_stack
            .pop()
            .unwrap_or_else(|| FxHashSet::with_hasher(FxBuildHasher))
    }
}

/// Validate every expression in a slice sequentially.
fn check_expr_slice(checker: &mut SymtableChecker<'_>, exprs: &[Expr]) {
    for item in exprs {
        expr::check_expr(checker, item);
    }
}

/// Worklist item for iterative structural `match` pattern validation.
enum PatCheckWork<'a> {
    /// Validate one nested `Pattern` node.
    Visit(&'a Pattern),
    /// Record one bound identifier name into the active alternative's binding set.
    BindIdent(&'a str),
    /// Push a fresh binding set onto `names_stack` for the next `MatchOr` branch.
    EnterAlt,
    /// Compare all `alt_count` alternative sets and merge them into the enclosing set.
    FinishOr {
        /// Span of the `MatchOr` node for mismatch diagnostics.
        range: TextRange,
        /// Number of alternative branches pushed on `names_stack`.
        alt_count: usize,
    },
}

/// Queue every branch of a `MatchOr` pattern in reverse order, each preceded by `EnterAlt`.
fn push_or_pattern_alts<'a>(patterns: &'a [Pattern], work: &mut Vec<PatCheckWork<'a>>) {
    for item in patterns.iter().rev() {
        work.push(PatCheckWork::Visit(item));
        work.push(PatCheckWork::EnterAlt);
    }
}
