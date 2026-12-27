//! Iterative expression, parameter, argument, and comprehension checker for `symtable_check`.

use super::super::super::schemas;
use super::super::symtable_decls;
use super::{SymtableChecker, WalrusRule};
use ruff_python_ast::{
    Arguments, Comprehension, Expr, ExprLambda, ExprNamed, FStringPartRef,
    InterpolatedStringElement, Parameters,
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
    /// Visit interpolated f-string / t-string elements iteratively.
    Interp(&'a [InterpolatedStringElement]),
}

/// Whether one comprehension target hash set contains `name` in O(1).
fn target_set_contains(targets: &FxHashSet<String>, name: &str) -> Flag {
    if targets.contains(name) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Queue interpolated string elements onto `stack` in reverse LIFO order.
fn push_interp_elements<'a>(
    elements: &'a [InterpolatedStringElement],
    stack: &mut Vec<ExprCheckWork<'a>>,
) {
    for elt in elements.iter().rev() {
        if let InterpolatedStringElement::Interpolation(interp) = elt {
            if let Some(spec) = &interp.format_spec {
                stack.push(ExprCheckWork::Interp(&spec.elements));
            }
            stack.push(ExprCheckWork::Expr(&interp.expression));
        }
    }
}

/// Queue one trailing comprehension clause onto `stack` in forward evaluation order.
fn push_comp_clause<'a>(comp: &'a Comprehension, stack: &mut Vec<ExprCheckWork<'a>>) {
    stack.push(ExprCheckWork::Expr(&comp.iter));
    stack.push(ExprCheckWork::Expr(&comp.target));
    for cond in &comp.ifs {
        stack.push(ExprCheckWork::Expr(cond));
    }
}

/// Validate a call or class-base `Arguments` node for duplicate kwargs and queue child exprs.
fn check_and_queue_arguments<'a>(
    checker: &mut SymtableChecker<'_>,
    args: &'a Arguments,
    stack: &mut Vec<ExprCheckWork<'a>>,
) {
    let base = stack.len();
    for arg in &args.args {
        stack.push(ExprCheckWork::Expr(arg));
    }
    if args.keywords.len() <= 1 {
        for kw in &args.keywords {
            stack.push(ExprCheckWork::Expr(&kw.value));
        }
    } else {
        let mut seen_kw: FxHashSet<Cow<'_, str>> = FxHashSet::with_hasher(FxBuildHasher);
        for kw in &args.keywords {
            if let Some(arg_name) = &kw.arg {
                let norm = schemas::nfkc_ident(arg_name.as_str());
                if !seen_kw.insert(norm) {
                    checker.out.push(symtable_decls::span_of(kw.range()));
                }
            }
            stack.push(ExprCheckWork::Expr(&kw.value));
        }
    }
    if let Some(added) = stack.get_mut(base..) {
        added.reverse();
    }
}

/// Check parameters for duplicate names, queue defaults & annotations onto `stack`, and return names.
fn check_and_queue_parameters<'a>(
    checker: &mut SymtableChecker<'_>,
    params: &'a Parameters,
    stack: &mut Vec<ExprCheckWork<'a>>,
) -> FxHashSet<Cow<'a, str>> {
    let mut seen: FxHashSet<Cow<'a, str>> = FxHashSet::with_hasher(FxBuildHasher);
    let base = stack.len();
    for param in params
        .posonlyargs
        .iter()
        .chain(&params.args)
        .chain(&params.kwonlyargs)
    {
        let norm = schemas::nfkc_ident(param.parameter.name.as_str());
        if !seen.insert(norm) {
            checker
                .out
                .push(symtable_decls::span_of(param.parameter.name.range()));
        }
        if let Some(ann) = &param.parameter.annotation {
            stack.push(ExprCheckWork::Annotation(ann));
        }
        if let Some(def) = &param.default {
            stack.push(ExprCheckWork::Expr(def));
        }
    }
    if let Some(vararg) = &params.vararg {
        let norm = schemas::nfkc_ident(vararg.name.as_str());
        if !seen.insert(norm) {
            checker
                .out
                .push(symtable_decls::span_of(vararg.name.range()));
        }
        if let Some(ann) = &vararg.annotation {
            stack.push(ExprCheckWork::Annotation(ann));
        }
    }
    if let Some(kwarg) = &params.kwarg {
        let norm = schemas::nfkc_ident(kwarg.name.as_str());
        if !seen.insert(norm) {
            checker
                .out
                .push(symtable_decls::span_of(kwarg.name.range()));
        }
        if let Some(ann) = &kwarg.annotation {
            stack.push(ExprCheckWork::Annotation(ann));
        }
    }
    if let Some(added) = stack.get_mut(base..) {
        added.reverse();
    }
    seen
}

/// Validate one walrus (`:=`) target against active walrus and comprehension rules.
fn check_named_expr<'a>(
    checker: &mut SymtableChecker<'_>,
    named: &'a ExprNamed,
    stack: &mut Vec<ExprCheckWork<'a>>,
) {
    if checker.walrus == WalrusRule::Forbidden {
        checker.out.push(symtable_decls::span_of(named.range()));
    } else if let Expr::Name(target) = named.target.as_ref() {
        let norm = schemas::nfkc_ident(target.id.as_str());
        for targets in &checker.comp_targets {
            if target_set_contains(targets, norm.as_ref()) == Flag::Raised {
                checker.out.push(symtable_decls::span_of(target.range()));
                break;
            }
        }
    } else {
        // Non-identifier walrus targets are already rejected by the parser.
    }
    stack.push(ExprCheckWork::Expr(&named.value));
}

/// Queue child expressions of non-binding compound expression variants onto `stack`.
fn push_compound_expr<'a>(expr: &'a Expr, stack: &mut Vec<ExprCheckWork<'a>>) {
    match expr {
        Expr::BoolOp(op) => stack.extend(op.values.iter().rev().map(ExprCheckWork::Expr)),
        Expr::BinOp(op) => {
            stack.push(ExprCheckWork::Expr(&op.right));
            stack.push(ExprCheckWork::Expr(&op.left));
        }
        Expr::UnaryOp(op) => stack.push(ExprCheckWork::Expr(&op.operand)),
        Expr::If(cond) => {
            stack.push(ExprCheckWork::Expr(&cond.orelse));
            stack.push(ExprCheckWork::Expr(&cond.body));
            stack.push(ExprCheckWork::Expr(&cond.test));
        }
        Expr::Dict(dict) => {
            for item in dict.items.iter().rev() {
                stack.push(ExprCheckWork::Expr(&item.value));
                if let Some(key) = &item.key {
                    stack.push(ExprCheckWork::Expr(key));
                }
            }
        }
        Expr::Set(set_expr) => stack.extend(set_expr.elts.iter().rev().map(ExprCheckWork::Expr)),
        Expr::List(list) => stack.extend(list.elts.iter().rev().map(ExprCheckWork::Expr)),
        Expr::Tuple(tup) => stack.extend(tup.elts.iter().rev().map(ExprCheckWork::Expr)),
        Expr::Await(aw) => stack.push(ExprCheckWork::Expr(&aw.value)),
        Expr::Yield(y) => {
            if let Some(val) = &y.value {
                stack.push(ExprCheckWork::Expr(val));
            }
        }
        Expr::YieldFrom(yf) => stack.push(ExprCheckWork::Expr(&yf.value)),
        Expr::Compare(cmp) => stack.extend(cmp.operands.iter().rev().map(ExprCheckWork::Expr)),
        Expr::Attribute(attr) => stack.push(ExprCheckWork::Expr(&attr.value)),
        Expr::Subscript(sub) => {
            stack.push(ExprCheckWork::Expr(&sub.slice));
            stack.push(ExprCheckWork::Expr(&sub.value));
        }
        Expr::Starred(st) => stack.push(ExprCheckWork::Expr(&st.value)),
        Expr::Slice(sl) => {
            if let Some(step) = &sl.step {
                stack.push(ExprCheckWork::Expr(step));
            }
            if let Some(hi) = &sl.upper {
                stack.push(ExprCheckWork::Expr(hi));
            }
            if let Some(lo) = &sl.lower {
                stack.push(ExprCheckWork::Expr(lo));
            }
        }
        Expr::FString(fstr) => {
            let base = stack.len();
            for part in &fstr.value {
                if let FStringPartRef::FString(fs) = part {
                    stack.push(ExprCheckWork::Interp(&fs.elements));
                }
            }
            if let Some(added) = stack.get_mut(base..) {
                added.reverse();
            }
        }
        Expr::TString(tstr) => {
            let base = stack.len();
            for ts in &tstr.value {
                stack.push(ExprCheckWork::Interp(&ts.elements));
            }
            if let Some(added) = stack.get_mut(base..) {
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

/// Queue a comprehension's first iter and deferred inner frame onto `stack`.
fn queue_comprehension<'a>(
    generators: &'a [Comprehension],
    elts: CompElts<'a>,
    stack: &mut Vec<ExprCheckWork<'a>>,
) {
    if let Some((first, rest)) = generators.split_first() {
        stack.push(ExprCheckWork::EnterComp {
            generators,
            first,
            rest,
            elts,
        });
        stack.push(ExprCheckWork::Expr(&first.iter));
    }
}

/// Process one popped `ExprCheckWork::Expr` item.
fn step_expr<'a>(
    checker: &mut SymtableChecker<'_>,
    expr: &'a Expr,
    stack: &mut Vec<ExprCheckWork<'a>>,
) {
    match expr {
        Expr::Named(named) => check_named_expr(checker, named, stack),
        Expr::Call(call) => {
            check_and_queue_arguments(checker, &call.arguments, stack);
            stack.push(ExprCheckWork::Expr(&call.func));
        }
        Expr::Lambda(lam) => queue_lambda(checker, lam, stack),
        Expr::ListComp(comp) => {
            queue_comprehension(&comp.generators, CompElts::Single(&comp.elt), stack);
        }
        Expr::SetComp(comp) => {
            queue_comprehension(&comp.generators, CompElts::Single(&comp.elt), stack);
        }
        Expr::Generator(comp) => {
            queue_comprehension(&comp.generators, CompElts::Single(&comp.elt), stack);
        }
        Expr::DictComp(comp) => {
            let elts = match &comp.key {
                Some(key) => CompElts::KeyValue(key, &comp.value),
                None => CompElts::Single(&comp.value),
            };
            queue_comprehension(&comp.generators, elts, stack);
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
        | Expr::TString(_) => push_compound_expr(expr, stack),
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

/// Queue a `lambda` expression's parameter defaults/annotations followed by its isolated body.
fn queue_lambda<'a>(
    checker: &mut SymtableChecker<'_>,
    lam: &'a ExprLambda,
    stack: &mut Vec<ExprCheckWork<'a>>,
) {
    stack.push(ExprCheckWork::EnterLambdaBody(&lam.body));
    if let Some(params) = &lam.parameters {
        let param_names = check_and_queue_parameters(checker, params, stack);
        debug_assert!(param_names.len() < usize::MAX, "lambda params checked");
    }
}

/// Push local comprehension targets onto `checker.comp_targets` and queue inner comprehension work.
fn enter_comp<'a>(
    checker: &mut SymtableChecker<'_>,
    generators: &'a [Comprehension],
    first: &'a Comprehension,
    rest: &'a [Comprehension],
    elts: CompElts<'a>,
    stack: &mut Vec<ExprCheckWork<'a>>,
) {
    let mut local_targets = FxHashSet::with_hasher(FxBuildHasher);
    for comp in generators {
        checker.check_bare_starred(&comp.target);
        symtable_decls::collect_target_names(&comp.target, &mut local_targets);
    }
    checker.comp_targets.push(local_targets);
    stack.push(ExprCheckWork::PopCompTargets);
    let base = stack.len();
    stack.push(ExprCheckWork::Expr(&first.target));
    for cond in &first.ifs {
        stack.push(ExprCheckWork::Expr(cond));
    }
    for comp in rest {
        push_comp_clause(comp, stack);
    }
    match elts {
        CompElts::Single(elt) => stack.push(ExprCheckWork::Expr(elt)),
        CompElts::KeyValue(key, val) => {
            stack.push(ExprCheckWork::Expr(key));
            stack.push(ExprCheckWork::Expr(val));
        }
    }
    if let Some(added) = stack.get_mut(base..) {
        added.reverse();
    }
}

/// Drain an iterative [`ExprCheckWork`] stack without any native-stack recursion.
fn drain_expr_work(checker: &mut SymtableChecker<'_>, stack: &mut Vec<ExprCheckWork<'_>>) {
    while let Some(work) = stack.pop() {
        match work {
            ExprCheckWork::Expr(expr) => step_expr(checker, expr, stack),
            ExprCheckWork::Annotation(expr) => {
                let rule = if checker.future_annotations == Flag::Raised {
                    WalrusRule::Forbidden
                } else {
                    checker.walrus
                };
                let prev = checker.walrus;
                checker.walrus = rule;
                stack.push(ExprCheckWork::RestoreWalrus(prev));
                stack.push(ExprCheckWork::Expr(expr));
            }
            ExprCheckWork::RestoreWalrus(prev) => checker.walrus = prev,
            ExprCheckWork::EnterLambdaBody(body) => {
                let saved = std::mem::take(&mut checker.comp_targets);
                stack.push(ExprCheckWork::RestoreComps(saved));
                stack.push(ExprCheckWork::Expr(body));
            }
            ExprCheckWork::RestoreComps(saved) => checker.comp_targets = saved,
            ExprCheckWork::EnterComp {
                generators,
                first,
                rest,
                elts,
            } => enter_comp(checker, generators, first, rest, elts, stack),
            ExprCheckWork::PopCompTargets => {
                let popped = checker.comp_targets.pop();
                debug_assert!(popped.is_some(), "matching comprehension target frame");
            }
            ExprCheckWork::Interp(elements) => push_interp_elements(elements, stack),
        }
    }
}

/// Iteratively validate one expression under the active `checker.walrus` rule.
pub(super) fn check_expr(checker: &mut SymtableChecker<'_>, expr: &Expr) {
    let mut stack = vec![ExprCheckWork::Expr(expr)];
    drain_expr_work(checker, &mut stack);
}

/// Iteratively validate one expression under an explicit temporary `WalrusRule`.
pub(super) fn check_expr_with_walrus(
    checker: &mut SymtableChecker<'_>,
    expr: &Expr,
    rule: WalrusRule,
) {
    let prev = checker.walrus;
    checker.walrus = rule;
    let mut stack = vec![
        ExprCheckWork::RestoreWalrus(prev),
        ExprCheckWork::Expr(expr),
    ];
    drain_expr_work(checker, &mut stack);
}

/// Iteratively validate one annotation expression under PEP 563 walrus rules.
pub(super) fn check_annotation(checker: &mut SymtableChecker<'_>, expr: &Expr) {
    let mut stack = vec![ExprCheckWork::Annotation(expr)];
    drain_expr_work(checker, &mut stack);
}

/// Check function parameters for duplicates, iteratively check defaults/annotations, and return names.
pub(super) fn check_parameters<'a>(
    checker: &mut SymtableChecker<'_>,
    params: &'a Parameters,
) -> FxHashSet<Cow<'a, str>> {
    let mut stack = Vec::new();
    let seen = check_and_queue_parameters(checker, params, &mut stack);
    drain_expr_work(checker, &mut stack);
    seen
}

/// Check call or class-base arguments for duplicate keyword names and iteratively check values.
pub(super) fn check_arguments(checker: &mut SymtableChecker<'_>, args: &Arguments) {
    let mut stack = Vec::new();
    check_and_queue_arguments(checker, args, &mut stack);
    drain_expr_work(checker, &mut stack);
}
