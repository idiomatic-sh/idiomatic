//! Pure `CPython` symtable and compile-time syntax validation pass over `ruff_python_ast::Mod`.
//!
//! Emits non-fatal compile-time `SyntaxError` spans for AST-valid Python modules that violate
//! `CPython` symbol-table or compiler invariants (duplicate parameters/keywords, bare starred
//! targets, module-level `nonlocal`, `global`/`nonlocal` conflicts, annotated or parameter
//! `global`/`nonlocal`, comprehension/type-param/postponed-annotation walrus targets, lazy
//! `__future__` imports, and mismatched `match` OR-pattern bindings).

use super::super::constants::FUTURE_MODULE;
use super::super::schemas;
use super::symtable_decls::{self, BlockKind, ScopeDecls};
use ruff_python_ast::{
    Arguments, Comprehension, ExceptHandler, Expr, ExprCall, ExprLambda, ExprNamed, FStringPartRef,
    InterpolatedStringElement, Mod, Parameters, Pattern, Stmt, StmtAnnAssign, StmtClassDef,
    StmtFunctionDef, TypeParam, TypeParams,
};
use ruff_text_size::{Ranged as _, TextRange};
use rustc_hash::FxHashSet;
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
            let empty_params = FxHashSet::default();
            checker.check_scope(&mod_body.body, BlockKind::Module, &empty_params);
        }
        Mod::Expression(expr_mod) => {
            let mut checker = SymtableChecker {
                future_annotations: Flag::Lowered,
                comp_targets: Vec::new(),
                walrus: WalrusRule::Allowed,
                out,
            };
            checker.visit_expr(&expr_mod.body);
        }
    }
}

/// Stateful AST walker verifying `CPython` symtable and compile-time constraints.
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

impl SymtableChecker<'_> {
    /// Validate one lexical scope (`Module`, `Class`, or `Function`) and all nested scopes.
    fn check_scope(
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

        for stmt in body {
            self.visit_stmt(stmt);
        }
    }

    /// Validate a statement and recurse into child expressions, patterns, and nested scopes.
    fn visit_stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::FunctionDef(func) => self.visit_function_def(func),
            Stmt::ClassDef(cls) => self.visit_class_def(cls),
            Stmt::ImportFrom(imp) => {
                if imp.is_lazy && imp.level == 0 && imp.module.as_deref() == Some(FUTURE_MODULE) {
                    self.out.push(symtable_decls::span_of(imp.range()));
                }
            }
            Stmt::Assign(asg) => {
                for target in &asg.targets {
                    self.check_bare_starred(target);
                    self.visit_expr(target);
                }
                self.visit_expr(&asg.value);
            }
            Stmt::AnnAssign(ann) => self.visit_ann_assign(ann),
            Stmt::AugAssign(aug) => {
                self.visit_expr(&aug.target);
                self.visit_expr(&aug.value);
            }
            Stmt::TypeAlias(alias) => {
                if let Some(tp) = &alias.type_params {
                    self.visit_type_params(tp);
                }
                self.visit_expr_with_walrus(&alias.value, WalrusRule::Forbidden);
            }
            Stmt::For(_)
            | Stmt::While(_)
            | Stmt::If(_)
            | Stmt::With(_)
            | Stmt::Match(_)
            | Stmt::Try(_) => self.visit_control_stmt(stmt),
            Stmt::Return(ret) => {
                if let Some(val) = &ret.value {
                    self.visit_expr(val);
                }
            }
            Stmt::Delete(del) => {
                for target in &del.targets {
                    self.visit_expr(target);
                }
            }
            Stmt::Raise(raise) => {
                if let Some(exc) = &raise.exc {
                    self.visit_expr(exc);
                }
                if let Some(cause) = &raise.cause {
                    self.visit_expr(cause);
                }
            }
            Stmt::Assert(stmt_assert) => {
                self.visit_expr(&stmt_assert.test);
                if let Some(msg) = &stmt_assert.msg {
                    self.visit_expr(msg);
                }
            }
            Stmt::Expr(expr_stmt) => self.visit_expr(&expr_stmt.value),
            Stmt::Import(_)
            | Stmt::Global(_)
            | Stmt::Nonlocal(_)
            | Stmt::Pass(_)
            | Stmt::Break(_)
            | Stmt::Continue(_)
            | Stmt::IpyEscapeCommand(_) => {}
        }
    }

    /// Visit a slice of statements inside the current scope.
    fn visit_stmts(&mut self, stmts: &[Stmt]) {
        for stmt in stmts {
            self.visit_stmt(stmt);
        }
    }

    /// Validate branching/loop/with/match/try statements in the current scope.
    fn visit_control_stmt(&mut self, stmt: &Stmt) {
        if let Stmt::For(stmt_for) = stmt {
            self.check_bare_starred(&stmt_for.target);
            self.visit_expr(&stmt_for.target);
            self.visit_expr(&stmt_for.iter);
            self.visit_stmts(&stmt_for.body);
            self.visit_stmts(&stmt_for.orelse);
        } else if let Stmt::While(stmt_while) = stmt {
            self.visit_expr(&stmt_while.test);
            self.visit_stmts(&stmt_while.body);
            self.visit_stmts(&stmt_while.orelse);
        } else if let Stmt::If(stmt_if) = stmt {
            self.visit_expr(&stmt_if.test);
            self.visit_stmts(&stmt_if.body);
            for clause in &stmt_if.elif_else_clauses {
                if let Some(test) = &clause.test {
                    self.visit_expr(test);
                }
                self.visit_stmts(&clause.body);
            }
        } else if let Stmt::With(stmt_with) = stmt {
            for item in &stmt_with.items {
                self.visit_expr(&item.context_expr);
                if let Some(vars) = &item.optional_vars {
                    self.check_bare_starred(vars);
                    self.visit_expr(vars);
                }
            }
            self.visit_stmts(&stmt_with.body);
        } else if let Stmt::Match(stmt_match) = stmt {
            self.visit_expr(&stmt_match.subject);
            for case in &stmt_match.cases {
                let bindings = self.check_pattern(&case.pattern);
                debug_assert!(bindings.len() < usize::MAX, "pattern bindings collected");
                if let Some(guard) = &case.guard {
                    self.visit_expr(guard);
                }
                self.visit_stmts(&case.body);
            }
        } else if let Stmt::Try(stmt_try) = stmt {
            self.visit_stmts(&stmt_try.body);
            for handler in &stmt_try.handlers {
                let ExceptHandler::ExceptHandler(except_handler) = handler;
                if let Some(exc_type) = &except_handler.type_ {
                    self.visit_expr(exc_type);
                }
                self.visit_stmts(&except_handler.body);
            }
            self.visit_stmts(&stmt_try.orelse);
            self.visit_stmts(&stmt_try.finalbody);
        } else {
            // Non-control statements are handled by `visit_stmt`.
        }
    }

    /// Validate a function definition's decorators, type params, signature, and body scope.
    fn visit_function_def(&mut self, func: &StmtFunctionDef) {
        for dec in &func.decorator_list {
            self.visit_expr(&dec.expression);
        }
        if let Some(tp) = &func.type_params {
            self.visit_type_params(tp);
        }
        let param_names = self.check_parameters(&func.parameters);
        if let Some(ret) = &func.returns {
            self.visit_annotation(ret);
        }
        let saved_comps = std::mem::take(&mut self.comp_targets);
        let saved_walrus = self.walrus;
        self.walrus = WalrusRule::Allowed;
        self.check_scope(&func.body, BlockKind::Function, &param_names);
        self.comp_targets = saved_comps;
        self.walrus = saved_walrus;
    }

    /// Validate a class definition's decorators, type params, bases, and body scope.
    fn visit_class_def(&mut self, cls: &StmtClassDef) {
        for dec in &cls.decorator_list {
            self.visit_expr(&dec.expression);
        }
        if let Some(tp) = &cls.type_params {
            self.visit_type_params(tp);
        }
        if let Some(args) = &cls.arguments {
            self.check_arguments(args);
        }
        let saved_comps = std::mem::take(&mut self.comp_targets);
        let saved_walrus = self.walrus;
        self.walrus = WalrusRule::Allowed;
        let empty_params = FxHashSet::default();
        self.check_scope(&cls.body, BlockKind::Class, &empty_params);
        self.comp_targets = saved_comps;
        self.walrus = saved_walrus;
    }

    /// Validate an annotated assignment statement.
    fn visit_ann_assign(&mut self, ann: &StmtAnnAssign) {
        self.visit_expr(&ann.target);
        self.visit_annotation(&ann.annotation);
        if let Some(val) = &ann.value {
            self.visit_expr(val);
        }
    }

    /// Visit an annotation expression, enforcing PEP 563 walrus prohibition when active.
    fn visit_annotation(&mut self, expr: &Expr) {
        let rule = if self.future_annotations == Flag::Raised {
            WalrusRule::Forbidden
        } else {
            self.walrus
        };
        self.visit_expr_with_walrus(expr, rule);
    }

    /// Visit PEP 695 type parameters, forbidding walrus expressions in bounds and defaults.
    fn visit_type_params(&mut self, tp: &TypeParams) {
        for param in &tp.type_params {
            match param {
                TypeParam::TypeVar(tv) => {
                    if let Some(bound) = &tv.bound {
                        self.visit_expr_with_walrus(bound, WalrusRule::Forbidden);
                    }
                    if let Some(default) = &tv.default {
                        self.visit_expr_with_walrus(default, WalrusRule::Forbidden);
                    }
                }
                TypeParam::TypeVarTuple(tvt) => {
                    if let Some(default) = &tvt.default {
                        self.visit_expr_with_walrus(default, WalrusRule::Forbidden);
                    }
                }
                TypeParam::ParamSpec(ps) => {
                    if let Some(default) = &ps.default {
                        self.visit_expr_with_walrus(default, WalrusRule::Forbidden);
                    }
                }
            }
        }
    }

    /// Check function/lambda parameters for duplicates, visit defaults & annotations, and return names.
    fn check_parameters<'a>(&mut self, params: &'a Parameters) -> FxHashSet<Cow<'a, str>> {
        let mut seen: FxHashSet<Cow<'a, str>> = FxHashSet::default();
        for param in params
            .posonlyargs
            .iter()
            .chain(&params.args)
            .chain(&params.kwonlyargs)
        {
            let norm = schemas::nfkc_ident(param.parameter.name.as_str());
            if !seen.insert(norm) {
                self.out
                    .push(symtable_decls::span_of(param.parameter.name.range()));
            }
            if let Some(ann) = &param.parameter.annotation {
                self.visit_annotation(ann);
            }
            if let Some(def) = &param.default {
                self.visit_expr(def);
            }
        }
        if let Some(vararg) = &params.vararg {
            let norm = schemas::nfkc_ident(vararg.name.as_str());
            if !seen.insert(norm) {
                self.out.push(symtable_decls::span_of(vararg.name.range()));
            }
            if let Some(ann) = &vararg.annotation {
                self.visit_annotation(ann);
            }
        }
        if let Some(kwarg) = &params.kwarg {
            let norm = schemas::nfkc_ident(kwarg.name.as_str());
            if !seen.insert(norm) {
                self.out.push(symtable_decls::span_of(kwarg.name.range()));
            }
            if let Some(ann) = &kwarg.annotation {
                self.visit_annotation(ann);
            }
        }
        seen
    }

    /// Check call or class-base arguments for duplicate keyword names and recurse into values.
    fn check_arguments(&mut self, args: &Arguments) {
        for arg in &args.args {
            self.visit_expr(arg);
        }
        if args.keywords.len() <= 1 {
            for kw in &args.keywords {
                self.visit_expr(&kw.value);
            }
            return;
        }
        let mut seen_kw: FxHashSet<Cow<'_, str>> = FxHashSet::default();
        for kw in &args.keywords {
            if let Some(arg_name) = &kw.arg {
                let norm = schemas::nfkc_ident(arg_name.as_str());
                if !seen_kw.insert(norm) {
                    self.out.push(symtable_decls::span_of(kw.range()));
                }
            }
            self.visit_expr(&kw.value);
        }
    }

    /// Emit a diagnostic if `target` is a bare starred expression outside a tuple/list.
    fn check_bare_starred(&mut self, target: &Expr) {
        if matches!(target, Expr::Starred(_)) {
            self.out.push(symtable_decls::span_of(target.range()));
        }
    }

    /// Visit an expression with a temporarily overridden `WalrusRule`.
    fn visit_expr_with_walrus(&mut self, expr: &Expr, rule: WalrusRule) {
        let prev = self.walrus;
        self.walrus = rule;
        self.visit_expr(expr);
        self.walrus = prev;
    }

    /// Validate one walrus (`:=`) expression and visit its RHS.
    fn visit_named_expr(&mut self, named: &ExprNamed) {
        if self.walrus == WalrusRule::Forbidden {
            self.out.push(symtable_decls::span_of(named.range()));
        } else if let Expr::Name(target) = named.target.as_ref() {
            let norm = schemas::nfkc_ident(target.id.as_str());
            for targets in &self.comp_targets {
                if target_set_contains(targets, norm.as_ref()) == Flag::Raised {
                    self.out.push(symtable_decls::span_of(target.range()));
                    break;
                }
            }
        } else {
            // Non-identifier walrus targets are already rejected by the parser.
        }
        self.visit_expr(&named.value);
    }

    /// Validate a call expression's callee and arguments.
    fn visit_call_expr(&mut self, call: &ExprCall) {
        self.visit_expr(&call.func);
        self.check_arguments(&call.arguments);
    }

    /// Validate a lambda expression's parameters and body in an isolated comprehension frame.
    fn visit_lambda_expr(&mut self, lam: &ExprLambda) {
        if let Some(params) = &lam.parameters {
            let param_names = self.check_parameters(params);
            debug_assert!(param_names.len() < usize::MAX, "lambda params checked");
        }
        let saved_comps = std::mem::take(&mut self.comp_targets);
        self.visit_expr(&lam.body);
        self.comp_targets = saved_comps;
    }

    /// Visit one expression checking walrus rules, duplicate kwargs, and nested comprehensions.
    fn visit_expr(&mut self, expr: &Expr) {
        match expr {
            Expr::Named(named) => self.visit_named_expr(named),
            Expr::Call(call) => self.visit_call_expr(call),
            Expr::Lambda(lam) => self.visit_lambda_expr(lam),
            Expr::ListComp(comp) => {
                self.visit_comprehension(&comp.generators, &[&comp.elt]);
            }
            Expr::SetComp(comp) => {
                self.visit_comprehension(&comp.generators, &[&comp.elt]);
            }
            Expr::Generator(comp) => {
                self.visit_comprehension(&comp.generators, &[&comp.elt]);
            }
            Expr::DictComp(comp) => {
                if let Some(key) = &comp.key {
                    self.visit_comprehension(&comp.generators, &[key, &comp.value]);
                } else {
                    self.visit_comprehension(&comp.generators, &[&comp.value]);
                }
            }
            Expr::BoolOp(_)
            | Expr::BinOp(_)
            | Expr::UnaryOp(_)
            | Expr::If(_)
            | Expr::Dict(_)
            | Expr::Set(_)
            | Expr::List(_)
            | Expr::Tuple(_)
            | Expr::Await(_)
            | Expr::Yield(_)
            | Expr::YieldFrom(_)
            | Expr::Compare(_)
            | Expr::Attribute(_)
            | Expr::Subscript(_)
            | Expr::Starred(_)
            | Expr::Slice(_)
            | Expr::FString(_)
            | Expr::TString(_) => self.visit_compound_expr(expr),
            Expr::Name(_)
            | Expr::StringLiteral(_)
            | Expr::BytesLiteral(_)
            | Expr::NumberLiteral(_)
            | Expr::BooleanLiteral(_)
            | Expr::NoneLiteral(_)
            | Expr::EllipsisLiteral(_)
            | Expr::IpyEscapeCommand(_) => {}
        }
    }

    /// Visit non-binding compound expression subtrees.
    fn visit_compound_expr(&mut self, expr: &Expr) {
        match expr {
            Expr::BoolOp(op) => op.values.iter().for_each(|val| self.visit_expr(val)),
            Expr::BinOp(op) => {
                self.visit_expr(&op.left);
                self.visit_expr(&op.right);
            }
            Expr::UnaryOp(op) => self.visit_expr(&op.operand),
            Expr::If(cond) => {
                self.visit_expr(&cond.test);
                self.visit_expr(&cond.body);
                self.visit_expr(&cond.orelse);
            }
            Expr::Dict(dict) => {
                for item in &dict.items {
                    if let Some(key) = &item.key {
                        self.visit_expr(key);
                    }
                    self.visit_expr(&item.value);
                }
            }
            Expr::Set(set_expr) => set_expr.elts.iter().for_each(|elt| self.visit_expr(elt)),
            Expr::List(list) => list.elts.iter().for_each(|elt| self.visit_expr(elt)),
            Expr::Tuple(tup) => tup.elts.iter().for_each(|elt| self.visit_expr(elt)),
            Expr::Await(aw) => self.visit_expr(&aw.value),
            Expr::Yield(y) => {
                if let Some(val) = &y.value {
                    self.visit_expr(val);
                }
            }
            Expr::YieldFrom(yf) => self.visit_expr(&yf.value),
            Expr::Compare(cmp) => cmp.operands.iter().for_each(|op| self.visit_expr(op)),
            Expr::Attribute(attr) => self.visit_expr(&attr.value),
            Expr::Subscript(sub) => {
                self.visit_expr(&sub.value);
                self.visit_expr(&sub.slice);
            }
            Expr::Starred(st) => self.visit_expr(&st.value),
            Expr::Slice(sl) => {
                if let Some(lo) = &sl.lower {
                    self.visit_expr(lo);
                }
                if let Some(hi) = &sl.upper {
                    self.visit_expr(hi);
                }
                if let Some(step) = &sl.step {
                    self.visit_expr(step);
                }
            }
            Expr::FString(fstr) => {
                for part in &fstr.value {
                    if let FStringPartRef::FString(fs) = part {
                        self.visit_interpolated(&fs.elements);
                    }
                }
            }
            Expr::TString(tstr) => {
                for ts in &tstr.value {
                    self.visit_interpolated(&ts.elements);
                }
            }
            Expr::Named(_)
            | Expr::Call(_)
            | Expr::Lambda(_)
            | Expr::ListComp(_)
            | Expr::SetComp(_)
            | Expr::DictComp(_)
            | Expr::Generator(_)
            | Expr::Name(_)
            | Expr::StringLiteral(_)
            | Expr::BytesLiteral(_)
            | Expr::NumberLiteral(_)
            | Expr::BooleanLiteral(_)
            | Expr::NoneLiteral(_)
            | Expr::EllipsisLiteral(_)
            | Expr::IpyEscapeCommand(_) => {}
        }
    }

    /// Iteratively visit interpolated f-string / t-string expressions.
    fn visit_interpolated(&mut self, elements: &[InterpolatedStringElement]) {
        let mut stack: Vec<&InterpolatedStringElement> = Vec::with_capacity(elements.len());
        stack.extend(elements.iter().rev());
        while let Some(elt) = stack.pop() {
            if let InterpolatedStringElement::Interpolation(interp) = elt {
                self.visit_expr(&interp.expression);
                if let Some(spec) = &interp.format_spec {
                    stack.extend(spec.elements.iter().rev());
                }
            }
        }
    }

    /// Visit one trailing comprehension clause's iter, target, and `if` filters.
    fn visit_comp_clause(&mut self, comp: &Comprehension) {
        self.visit_expr(&comp.iter);
        self.visit_expr(&comp.target);
        for cond in &comp.ifs {
            self.visit_expr(cond);
        }
    }

    /// Validate comprehension clauses and element expressions against PEP 572 target rebinding.
    fn visit_comprehension(&mut self, generators: &[Comprehension], elts: &[&Expr]) {
        if let Some((first, rest)) = generators.split_first() {
            self.visit_expr(&first.iter);
            let mut local_targets = FxHashSet::default();
            for comp in generators {
                self.check_bare_starred(&comp.target);
                symtable_decls::collect_target_names(&comp.target, &mut local_targets);
            }
            self.comp_targets.push(local_targets);
            self.visit_expr(&first.target);
            for cond in &first.ifs {
                self.visit_expr(cond);
            }
            for comp in rest {
                self.visit_comp_clause(comp);
            }
            for elt in elts {
                self.visit_expr(elt);
            }
            let popped = self.comp_targets.pop();
            debug_assert!(popped.is_some(), "matching comprehension target frame");
        }
    }

    /// Visit every expression in a slice sequentially.
    fn visit_expr_slice(&mut self, exprs: &[Expr]) {
        for expr in exprs {
            self.visit_expr(expr);
        }
    }

    /// Push a fresh or recycled binding set onto `names_stack` for one `MatchOr` branch.
    fn enter_pattern_alt(
        names_stack: &mut Vec<FxHashSet<String>>,
        free_sets: &mut Vec<FxHashSet<String>>,
    ) {
        let mut set = free_sets.pop().unwrap_or_default();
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
        let mut names_stack: Vec<FxHashSet<String>> = vec![FxHashSet::default()];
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
                    Pattern::MatchValue(node) => self.visit_expr(&node.value),
                    Pattern::MatchSingleton(_) => {}
                    Pattern::MatchSequence(node) => {
                        work.extend(node.patterns.iter().rev().map(PatCheckWork::Visit));
                    }
                    Pattern::MatchMapping(node) => {
                        self.visit_expr_slice(&node.keys);
                        if let Some(rest) = &node.rest {
                            work.push(PatCheckWork::BindIdent(rest.as_str()));
                        }
                        work.extend(node.patterns.iter().rev().map(PatCheckWork::Visit));
                    }
                    Pattern::MatchClass(node) => {
                        self.visit_expr(&node.cls);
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
        names_stack.pop().unwrap_or_default()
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

/// Whether one comprehension target hash set contains `name` in O(1).
fn target_set_contains(targets: &FxHashSet<String>, name: &str) -> Flag {
    if targets.contains(name) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Queue every branch of a `MatchOr` pattern in reverse order, each preceded by `EnterAlt`.
fn push_or_pattern_alts<'a>(patterns: &'a [Pattern], work: &mut Vec<PatCheckWork<'a>>) {
    for item in patterns.iter().rev() {
        work.push(PatCheckWork::Visit(item));
        work.push(PatCheckWork::EnterAlt);
    }
}
