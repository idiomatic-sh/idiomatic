//! Iterative expression, parameter, argument, and comprehension checker for `symtable_check`.

use super::super::super::schemas;
use super::super::symtable_decls;
use super::{SymtableChecker, WalrusRule};
use ruff_python_ast::{
    Arguments, Comprehension, Expr, ExprNamed, FStringPartRef, InterpolatedStringElement,
    Parameters,
};
use ruff_text_size::Ranged as _;
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_language::Flag;
use std::borrow::Cow;

/// Element expression(s) inside a comprehension or generator expression.
#[derive(Clone, Copy)]
enum CompElts<'a> {
    /// Single element expression (`[elt ...]`, `{elt ...}`, `(elt ...)`).
    Single(&'a Expr),
    /// Dict comprehension key and value expressions.
    KeyValue(&'a Expr, &'a Expr),
}

/// Explicit worklist item driving iterative expression validation with zero recursion.
enum ExprCheckWork<'a> {
    /// Validate one Python expression node.
    Expr(&'a Expr),
    /// Validate an annotation expression with PEP 563 walrus rules.
    Annotation(&'a Expr),
    /// Restore `checker.walrus` after leaving an overridden subtree.
    RestoreWalrus(WalrusRule),
    /// Restore `checker.comp_targets` after leaving a `lambda` body.
    RestoreComps(Vec<FxHashSet<String>>),
    /// Enter a `lambda` body with an isolated comprehension target stack.
    EnterLambdaBody(&'a Expr),
    /// Push comprehension target names after `first.iter` finishes, then visit filters/rest/elts.
    EnterComp {
        /// All comprehension clauses (for collecting target names).
        generators: &'a [Comprehension],
        /// First clause (`iter` already checked in enclosing scope).
        first: &'a Comprehension,
        /// Trailing clauses evaluated inside the comprehension target frame.
        rest: &'a [Comprehension],
        /// Element expression(s) evaluated inside the comprehension target frame.
        elts: CompElts<'a>,
    },
    /// Pop the top comprehension target frame on comprehension exit.
    PopCompTargets,
    /// Queue one trailing comprehension clause (`iter`, `target`, `ifs`) in evaluation order.
    CompClause(&'a Comprehension),
    /// Visit interpolated f-string / t-string elements iteratively.
    Interp(&'a [InterpolatedStringElement]),
}

/// Cohesive iterative driver pairing `SymtableChecker` state with its expression worklist stack.
struct ExprChecker<'ast, 'chk, 'out> {
    /// Parent symtable checker holding active scope/walrus/diagnostic state.
    checker: &'chk mut SymtableChecker<'out>,
    /// Explicit LIFO expression worklist stack.
    stack: Vec<ExprCheckWork<'ast>>,
}

impl<'ast> ExprChecker<'ast, '_, '_> {
    /// Queue interpolated string elements onto `self.stack` in reverse LIFO order.
    fn push_interp_elements(&mut self, elements: &'ast [InterpolatedStringElement]) {
        for elt in elements.iter().rev() {
            if let InterpolatedStringElement::Interpolation(interp) = elt {
                if let Some(spec) = &interp.format_spec {
                    self.stack.push(ExprCheckWork::Interp(&spec.elements));
                }
                self.stack.push(ExprCheckWork::Expr(&interp.expression));
            }
        }
    }

    /// Validate a call or class-base `Arguments` node for duplicate kwargs and queue child exprs.
    fn check_and_queue_arguments(&mut self, args: &'ast Arguments) {
        let base = self.stack.len();
        for arg in &args.args {
            self.stack.push(ExprCheckWork::Expr(arg));
        }
        if args.keywords.len() <= 1 {
            for kw in &args.keywords {
                self.stack.push(ExprCheckWork::Expr(&kw.value));
            }
        } else {
            let mut seen_kw: FxHashSet<Cow<'_, str>> = FxHashSet::with_hasher(FxBuildHasher);
            for kw in &args.keywords {
                if let Some(arg_name) = &kw.arg {
                    let norm = schemas::nfkc_ident(arg_name.as_str());
                    if !seen_kw.insert(norm) {
                        self.checker.out.push(symtable_decls::span_of(kw.range()));
                    }
                }
                self.stack.push(ExprCheckWork::Expr(&kw.value));
            }
        }
        if let Some(added) = self.stack.get_mut(base..) {
            added.reverse();
        }
    }

    /// Check parameters for duplicate names, queue defaults & annotations, and return normalized names.
    fn check_and_queue_parameters(
        &mut self,
        params: &'ast Parameters,
    ) -> FxHashSet<Cow<'ast, str>> {
        let mut seen: FxHashSet<Cow<'ast, str>> = FxHashSet::with_hasher(FxBuildHasher);
        let base = self.stack.len();
        for param in params
            .posonlyargs
            .iter()
            .chain(&params.args)
            .chain(&params.kwonlyargs)
        {
            let norm = schemas::nfkc_ident(param.parameter.name.as_str());
            if !seen.insert(norm) {
                self.checker
                    .out
                    .push(symtable_decls::span_of(param.parameter.name.range()));
            }
            if let Some(ann) = &param.parameter.annotation {
                self.stack.push(ExprCheckWork::Annotation(ann));
            }
            if let Some(def) = &param.default {
                self.stack.push(ExprCheckWork::Expr(def));
            }
        }
        if let Some(vararg) = &params.vararg {
            let norm = schemas::nfkc_ident(vararg.name.as_str());
            if !seen.insert(norm) {
                self.checker
                    .out
                    .push(symtable_decls::span_of(vararg.name.range()));
            }
            if let Some(ann) = &vararg.annotation {
                self.stack.push(ExprCheckWork::Annotation(ann));
            }
        }
        if let Some(kwarg) = &params.kwarg {
            let norm = schemas::nfkc_ident(kwarg.name.as_str());
            if !seen.insert(norm) {
                self.checker
                    .out
                    .push(symtable_decls::span_of(kwarg.name.range()));
            }
            if let Some(ann) = &kwarg.annotation {
                self.stack.push(ExprCheckWork::Annotation(ann));
            }
        }
        if let Some(added) = self.stack.get_mut(base..) {
            added.reverse();
        }
        seen
    }

    /// Validate one walrus (`:=`) target against active walrus and comprehension rules.
    fn check_named_expr(&mut self, named: &'ast ExprNamed) {
        if self.checker.walrus == WalrusRule::Forbidden {
            self.checker
                .out
                .push(symtable_decls::span_of(named.range()));
        } else if let Expr::Name(target) = named.target.as_ref() {
            let norm = schemas::nfkc_ident(target.id.as_str());
            for targets in &self.checker.comp_targets {
                if symtable_decls::has_name(targets, norm.as_ref()) == Flag::Raised {
                    self.checker
                        .out
                        .push(symtable_decls::span_of(target.range()));
                    break;
                }
            }
        } else {
            // Non-identifier walrus targets are already rejected by the parser.
        }
        self.stack.push(ExprCheckWork::Expr(&named.value));
    }

    /// Queue child expressions of non-binding compound expression variants onto `self.stack`.
    fn push_compound_expr(&mut self, expr: &'ast Expr) {
        match expr {
            Expr::BoolOp(op) => self
                .stack
                .extend(op.values.iter().rev().map(ExprCheckWork::Expr)),
            Expr::BinOp(op) => {
                self.stack.push(ExprCheckWork::Expr(&op.right));
                self.stack.push(ExprCheckWork::Expr(&op.left));
            }
            Expr::UnaryOp(op) => self.stack.push(ExprCheckWork::Expr(&op.operand)),
            Expr::If(cond) => {
                self.stack.push(ExprCheckWork::Expr(&cond.orelse));
                self.stack.push(ExprCheckWork::Expr(&cond.body));
                self.stack.push(ExprCheckWork::Expr(&cond.test));
            }
            Expr::Dict(dict) => {
                for item in dict.items.iter().rev() {
                    self.stack.push(ExprCheckWork::Expr(&item.value));
                    if let Some(key) = &item.key {
                        self.stack.push(ExprCheckWork::Expr(key));
                    }
                }
            }
            Expr::Set(set_expr) => self
                .stack
                .extend(set_expr.elts.iter().rev().map(ExprCheckWork::Expr)),
            Expr::List(list) => self
                .stack
                .extend(list.elts.iter().rev().map(ExprCheckWork::Expr)),
            Expr::Tuple(tup) => self
                .stack
                .extend(tup.elts.iter().rev().map(ExprCheckWork::Expr)),
            Expr::Await(aw) => self.stack.push(ExprCheckWork::Expr(&aw.value)),
            Expr::Yield(y) => {
                if let Some(val) = &y.value {
                    self.stack.push(ExprCheckWork::Expr(val));
                }
            }
            Expr::YieldFrom(yf) => self.stack.push(ExprCheckWork::Expr(&yf.value)),
            Expr::Compare(cmp) => self
                .stack
                .extend(cmp.operands.iter().rev().map(ExprCheckWork::Expr)),
            Expr::Attribute(attr) => self.stack.push(ExprCheckWork::Expr(&attr.value)),
            Expr::Subscript(sub) => {
                self.stack.push(ExprCheckWork::Expr(&sub.slice));
                self.stack.push(ExprCheckWork::Expr(&sub.value));
            }
            Expr::Starred(st) => self.stack.push(ExprCheckWork::Expr(&st.value)),
            Expr::Slice(sl) => {
                if let Some(step) = &sl.step {
                    self.stack.push(ExprCheckWork::Expr(step));
                }
                if let Some(hi) = &sl.upper {
                    self.stack.push(ExprCheckWork::Expr(hi));
                }
                if let Some(lo) = &sl.lower {
                    self.stack.push(ExprCheckWork::Expr(lo));
                }
            }
            Expr::FString(fstr) => {
                let base = self.stack.len();
                for part in &fstr.value {
                    if let FStringPartRef::FString(fs) = part {
                        self.stack.push(ExprCheckWork::Interp(&fs.elements));
                    }
                }
                if let Some(added) = self.stack.get_mut(base..) {
                    added.reverse();
                }
            }
            Expr::TString(tstr) => {
                let base = self.stack.len();
                for ts in &tstr.value {
                    self.stack.push(ExprCheckWork::Interp(&ts.elements));
                }
                if let Some(added) = self.stack.get_mut(base..) {
                    added.reverse();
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

    /// Queue a comprehension's first iter and deferred inner frame onto `self.stack`.
    fn queue_comprehension(&mut self, generators: &'ast [Comprehension], elts: CompElts<'ast>) {
        if let Some((first, rest)) = generators.split_first() {
            self.stack.push(ExprCheckWork::EnterComp {
                generators,
                first,
                rest,
                elts,
            });
            self.stack.push(ExprCheckWork::Expr(&first.iter));
        }
    }

    /// Push local comprehension targets onto `checker.comp_targets` and queue inner comprehension work.
    fn enter_comp(
        &mut self,
        generators: &'ast [Comprehension],
        first: &'ast Comprehension,
        rest: &'ast [Comprehension],
        elts: CompElts<'ast>,
    ) {
        let mut local_targets = FxHashSet::with_hasher(FxBuildHasher);
        for comp in generators {
            self.checker.check_bare_starred(&comp.target);
            symtable_decls::collect_target_names(&comp.target, &mut local_targets);
        }
        self.checker.comp_targets.push(local_targets);
        self.stack.push(ExprCheckWork::PopCompTargets);
        let base = self.stack.len();
        self.stack.push(ExprCheckWork::Expr(&first.target));
        for cond in &first.ifs {
            self.stack.push(ExprCheckWork::Expr(cond));
        }
        for comp in rest {
            self.stack.push(ExprCheckWork::CompClause(comp));
        }
        match elts {
            CompElts::Single(elt) => self.stack.push(ExprCheckWork::Expr(elt)),
            CompElts::KeyValue(key, val) => {
                self.stack.push(ExprCheckWork::Expr(key));
                self.stack.push(ExprCheckWork::Expr(val));
            }
        }
        if let Some(added) = self.stack.get_mut(base..) {
            added.reverse();
        }
    }

    /// Drain `self.stack` iteratively without any native-stack recursion.
    fn drain(&mut self) {
        while let Some(work) = self.stack.pop() {
            match work {
                ExprCheckWork::Expr(expr) => match expr {
                    Expr::Named(named) => self.check_named_expr(named),
                    Expr::Call(call) => {
                        self.check_and_queue_arguments(&call.arguments);
                        self.stack.push(ExprCheckWork::Expr(&call.func));
                    }
                    Expr::Lambda(lam) => {
                        self.stack.push(ExprCheckWork::EnterLambdaBody(&lam.body));
                        if let Some(params) = &lam.parameters {
                            let param_names = self.check_and_queue_parameters(params);
                            debug_assert!(param_names.len() < usize::MAX, "lambda params checked");
                        }
                    }
                    Expr::ListComp(comp) => {
                        self.queue_comprehension(&comp.generators, CompElts::Single(&comp.elt));
                    }
                    Expr::SetComp(comp) => {
                        self.queue_comprehension(&comp.generators, CompElts::Single(&comp.elt));
                    }
                    Expr::Generator(comp) => {
                        self.queue_comprehension(&comp.generators, CompElts::Single(&comp.elt));
                    }
                    Expr::DictComp(comp) => {
                        let elts = match &comp.key {
                            Some(key) => CompElts::KeyValue(key, &comp.value),
                            None => CompElts::Single(&comp.value),
                        };
                        self.queue_comprehension(&comp.generators, elts);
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
                    | Expr::TString(_) => self.push_compound_expr(expr),
                    Expr::Name(_)
                    | Expr::StringLiteral(_)
                    | Expr::BytesLiteral(_)
                    | Expr::NumberLiteral(_)
                    | Expr::BooleanLiteral(_)
                    | Expr::NoneLiteral(_)
                    | Expr::EllipsisLiteral(_)
                    | Expr::IpyEscapeCommand(_) => {}
                },
                ExprCheckWork::Annotation(expr) => {
                    let rule = if self.checker.future_annotations == Flag::Raised {
                        WalrusRule::Forbidden
                    } else {
                        self.checker.walrus
                    };
                    let prev = self.checker.walrus;
                    self.checker.walrus = rule;
                    self.stack.push(ExprCheckWork::RestoreWalrus(prev));
                    self.stack.push(ExprCheckWork::Expr(expr));
                }
                ExprCheckWork::RestoreWalrus(prev) => self.checker.walrus = prev,
                ExprCheckWork::EnterLambdaBody(body) => {
                    let saved = std::mem::take(&mut self.checker.comp_targets);
                    self.stack.push(ExprCheckWork::RestoreComps(saved));
                    self.stack.push(ExprCheckWork::Expr(body));
                }
                ExprCheckWork::RestoreComps(saved) => self.checker.comp_targets = saved,
                ExprCheckWork::EnterComp {
                    generators,
                    first,
                    rest,
                    elts,
                } => self.enter_comp(generators, first, rest, elts),
                ExprCheckWork::PopCompTargets => {
                    let popped = self.checker.comp_targets.pop();
                    debug_assert!(popped.is_some(), "matching comprehension target frame");
                }
                ExprCheckWork::CompClause(comp) => {
                    self.stack
                        .extend(comp.ifs.iter().rev().map(ExprCheckWork::Expr));
                    self.stack.push(ExprCheckWork::Expr(&comp.target));
                    self.stack.push(ExprCheckWork::Expr(&comp.iter));
                }
                ExprCheckWork::Interp(elements) => self.push_interp_elements(elements),
            }
        }
    }
}

/// Iteratively validate one expression under the active `checker.walrus` rule.
pub(super) fn check_expr(checker: &mut SymtableChecker<'_>, expr: &Expr) {
    let mut driver = ExprChecker {
        checker,
        stack: vec![ExprCheckWork::Expr(expr)],
    };
    driver.drain();
}

/// Iteratively validate one expression under an explicit temporary `WalrusRule`.
pub(super) fn check_expr_with_walrus(
    checker: &mut SymtableChecker<'_>,
    expr: &Expr,
    rule: WalrusRule,
) {
    let prev = checker.walrus;
    checker.walrus = rule;
    let mut driver = ExprChecker {
        checker,
        stack: vec![
            ExprCheckWork::RestoreWalrus(prev),
            ExprCheckWork::Expr(expr),
        ],
    };
    driver.drain();
}

/// Iteratively validate one annotation expression under PEP 563 walrus rules.
pub(super) fn check_annotation(checker: &mut SymtableChecker<'_>, expr: &Expr) {
    let mut driver = ExprChecker {
        checker,
        stack: vec![ExprCheckWork::Annotation(expr)],
    };
    driver.drain();
}

/// Check function parameters for duplicates, iteratively check defaults/annotations, and return names.
pub(super) fn check_parameters<'a>(
    checker: &mut SymtableChecker<'_>,
    params: &'a Parameters,
) -> FxHashSet<Cow<'a, str>> {
    let mut driver = ExprChecker {
        checker,
        stack: Vec::new(),
    };
    let seen = driver.check_and_queue_parameters(params);
    driver.drain();
    seen
}

/// Check call or class-base arguments for duplicate keyword names and iteratively check values.
pub(super) fn check_arguments(checker: &mut SymtableChecker<'_>, args: &Arguments) {
    let mut driver = ExprChecker {
        checker,
        stack: Vec::new(),
    };
    driver.check_and_queue_arguments(args);
    driver.drain();
}
