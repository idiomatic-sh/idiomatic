//! Iterative expression, parameter, argument, and comprehension checker for `symtable_check`.

use super::super::super::schemas;
use super::super::symtable_decls;
use super::{SymtableChecker, WalrusRule};
use ruff_python_ast::{
    Arguments, Comprehension, Expr, ExprNamed, FStringPartRef, InterpolatedStringElement,
    Parameters,
};
use ruff_text_size::{Ranged as _, TextRange};
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_language::Flag;
use std::borrow::Cow;

/// Upper bound on keyword/parameter counts checked via zero-alloc O(k^2) stack scan.
pub(super) const SMALL_IDENT_SCAN_LIMIT: usize = 8;

/// Element expression(s) inside a comprehension or generator expression.
#[derive(Clone, Copy)]
pub(super) enum CompElts<'a> {
    /// Single element expression (`[elt ...]`, `{elt ...}`, `(elt ...)`).
    Single(&'a Expr),
    /// Dict comprehension key and value expressions.
    KeyValue(&'a Expr, &'a Expr),
}

/// Explicit worklist item driving iterative expression validation with zero recursion.
pub(super) enum ExprCheckWork<'a> {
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

/// Compare two Python identifiers for PEP 3131 NFKC equality with a zero-alloc ASCII fast path.
#[inline]
fn same_nfkc_ident(left: &str, right: &str) -> Flag {
    if left == right {
        return Flag::Raised;
    }
    if left.is_ascii() && right.is_ascii() {
        return Flag::Lowered;
    }
    if schemas::nfkc_ident(left) == schemas::nfkc_ident(right) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Whether `expr` is a leaf node that requires no symtable or walrus checks.
#[inline]
const fn is_leaf_expr(expr: &Expr) -> Flag {
    match expr {
        Expr::Name(_)
        | Expr::StringLiteral(_)
        | Expr::BytesLiteral(_)
        | Expr::NumberLiteral(_)
        | Expr::BooleanLiteral(_)
        | Expr::NoneLiteral(_)
        | Expr::EllipsisLiteral(_)
        | Expr::IpyEscapeCommand(_) => Flag::Raised,
        Expr::BoolOp(_)
        | Expr::Named(_)
        | Expr::BinOp(_)
        | Expr::UnaryOp(_)
        | Expr::Lambda(_)
        | Expr::If(_)
        | Expr::Dict(_)
        | Expr::Set(_)
        | Expr::ListComp(_)
        | Expr::SetComp(_)
        | Expr::DictComp(_)
        | Expr::Generator(_)
        | Expr::Await(_)
        | Expr::Yield(_)
        | Expr::YieldFrom(_)
        | Expr::Compare(_)
        | Expr::Call(_)
        | Expr::FString(_)
        | Expr::TString(_)
        | Expr::Attribute(_)
        | Expr::Subscript(_)
        | Expr::Starred(_)
        | Expr::List(_)
        | Expr::Tuple(_)
        | Expr::Slice(_) => Flag::Lowered,
    }
}

/// Count total named parameters declared in `params`.
#[inline]
pub(super) fn parameter_count(params: &Parameters) -> usize {
    params
        .posonlyargs
        .len()
        .saturating_add(params.args.len())
        .saturating_add(params.kwonlyargs.len())
        .saturating_add(usize::from(params.vararg.is_some()))
        .saturating_add(usize::from(params.kwarg.is_some()))
}

/// Linear-scan `params` for an identifier matching the NFKC-normalized `target` name.
pub(super) fn params_contain_nfkc(params: &Parameters, target: &str) -> Flag {
    for param in params
        .posonlyargs
        .iter()
        .chain(&params.args)
        .chain(&params.kwonlyargs)
    {
        if same_nfkc_ident(param.parameter.name.as_str(), target) == Flag::Raised {
            return Flag::Raised;
        }
    }
    if let Some(vararg) = &params.vararg
        && same_nfkc_ident(vararg.name.as_str(), target) == Flag::Raised
    {
        return Flag::Raised;
    }
    if let Some(kwarg) = &params.kwarg
        && same_nfkc_ident(kwarg.name.as_str(), target) == Flag::Raised
    {
        return Flag::Raised;
    }
    Flag::Lowered
}

/// Populate `out` with NFKC-normalized parameter names from `params`.
pub(super) fn collect_param_nfkc_names<'ast>(
    params: &'ast Parameters,
    out: &mut FxHashSet<Cow<'ast, str>>,
) {
    out.extend(
        params
            .posonlyargs
            .iter()
            .chain(&params.args)
            .chain(&params.kwonlyargs)
            .map(|param| schemas::nfkc_ident(param.parameter.name.as_str())),
    );
    if let Some(vararg) = &params.vararg {
        out.extend(core::iter::once(schemas::nfkc_ident(vararg.name.as_str())));
    }
    if let Some(kwarg) = &params.kwarg {
        out.extend(core::iter::once(schemas::nfkc_ident(kwarg.name.as_str())));
    }
}

/// Queue interpolated string elements onto `checker.expr_stack` in reverse LIFO order.
fn push_interp_elements<'ast>(
    checker: &mut SymtableChecker<'ast, '_>,
    elements: &'ast [InterpolatedStringElement],
) {
    for elt in elements.iter().rev() {
        if let InterpolatedStringElement::Interpolation(interp) = elt {
            if let Some(spec) = &interp.format_spec {
                checker
                    .expr_stack
                    .push(ExprCheckWork::Interp(&spec.elements));
            }
            checker
                .expr_stack
                .push(ExprCheckWork::Expr(&interp.expression));
        }
    }
}

/// Validate a call or class-base `Arguments` node for duplicate kwargs and queue child exprs.
fn check_and_queue_arguments<'ast>(checker: &mut SymtableChecker<'ast, '_>, args: &'ast Arguments) {
    let base = checker.expr_stack.len();
    for arg in &args.args {
        checker.expr_stack.push(ExprCheckWork::Expr(arg));
    }
    let kw_len = args.keywords.len();
    if kw_len <= 1 {
        for kw in &args.keywords {
            checker.expr_stack.push(ExprCheckWork::Expr(&kw.value));
        }
    } else if kw_len <= SMALL_IDENT_SCAN_LIMIT {
        for (idx, kw) in args.keywords.iter().enumerate() {
            if let Some(arg_name) = &kw.arg
                && let Some(prev_kws) = args.keywords.get(..idx)
            {
                let raw = arg_name.as_str();
                for prev in prev_kws {
                    if let Some(prev_name) = &prev.arg
                        && same_nfkc_ident(prev_name.as_str(), raw) == Flag::Raised
                    {
                        checker.out.push(symtable_decls::span_of(kw.range()));
                        break;
                    }
                }
            }
            checker.expr_stack.push(ExprCheckWork::Expr(&kw.value));
        }
    } else {
        checker.ident_seen.clear();
        for kw in &args.keywords {
            if let Some(arg_name) = &kw.arg {
                let norm = schemas::nfkc_ident(arg_name.as_str());
                if !checker.ident_seen.insert(norm) {
                    checker.out.push(symtable_decls::span_of(kw.range()));
                }
            }
            checker.expr_stack.push(ExprCheckWork::Expr(&kw.value));
        }
    }
    if let Some(added) = checker.expr_stack.get_mut(base..) {
        added.reverse();
    }
}

/// Check `raw` against the stack-allocated prefix `seen[..*seen_len]` and record or emit duplicate.
fn check_small_param_name<'ast>(
    checker: &mut SymtableChecker<'ast, '_>,
    raw: &'ast str,
    range: TextRange,
    seen: &mut [&'ast str; SMALL_IDENT_SCAN_LIMIT],
    seen_len: &mut usize,
) {
    if let Some(prefix) = seen.get(..*seen_len) {
        for prev in prefix {
            if same_nfkc_ident(prev, raw) == Flag::Raised {
                checker.out.push(symtable_decls::span_of(range));
                return;
            }
        }
    }
    if let Some(slot) = seen.get_mut(*seen_len) {
        *slot = raw;
        *seen_len += 1;
    }
}

/// Check parameters for duplicate names and queue defaults & annotations onto `checker.expr_stack`.
fn check_and_queue_parameters<'ast>(
    checker: &mut SymtableChecker<'ast, '_>,
    params: &'ast Parameters,
) {
    let base = checker.expr_stack.len();
    if parameter_count(params) <= SMALL_IDENT_SCAN_LIMIT {
        let mut seen_small = [""; SMALL_IDENT_SCAN_LIMIT];
        let mut seen_len = 0_usize;
        for param in params
            .posonlyargs
            .iter()
            .chain(&params.args)
            .chain(&params.kwonlyargs)
        {
            check_small_param_name(
                checker,
                param.parameter.name.as_str(),
                param.parameter.name.range(),
                &mut seen_small,
                &mut seen_len,
            );
            if let Some(ann) = &param.parameter.annotation {
                checker.expr_stack.push(ExprCheckWork::Annotation(ann));
            }
            if let Some(def) = &param.default {
                checker.expr_stack.push(ExprCheckWork::Expr(def));
            }
        }
        if let Some(vararg) = &params.vararg {
            check_small_param_name(
                checker,
                vararg.name.as_str(),
                vararg.name.range(),
                &mut seen_small,
                &mut seen_len,
            );
            if let Some(ann) = &vararg.annotation {
                checker.expr_stack.push(ExprCheckWork::Annotation(ann));
            }
        }
        if let Some(kwarg) = &params.kwarg {
            check_small_param_name(
                checker,
                kwarg.name.as_str(),
                kwarg.name.range(),
                &mut seen_small,
                &mut seen_len,
            );
            if let Some(ann) = &kwarg.annotation {
                checker.expr_stack.push(ExprCheckWork::Annotation(ann));
            }
        }
    } else {
        checker.ident_seen.clear();
        for param in params
            .posonlyargs
            .iter()
            .chain(&params.args)
            .chain(&params.kwonlyargs)
        {
            let norm = schemas::nfkc_ident(param.parameter.name.as_str());
            if !checker.ident_seen.insert(norm) {
                checker
                    .out
                    .push(symtable_decls::span_of(param.parameter.name.range()));
            }
            if let Some(ann) = &param.parameter.annotation {
                checker.expr_stack.push(ExprCheckWork::Annotation(ann));
            }
            if let Some(def) = &param.default {
                checker.expr_stack.push(ExprCheckWork::Expr(def));
            }
        }
        if let Some(vararg) = &params.vararg {
            let norm = schemas::nfkc_ident(vararg.name.as_str());
            if !checker.ident_seen.insert(norm) {
                checker
                    .out
                    .push(symtable_decls::span_of(vararg.name.range()));
            }
            if let Some(ann) = &vararg.annotation {
                checker.expr_stack.push(ExprCheckWork::Annotation(ann));
            }
        }
        if let Some(kwarg) = &params.kwarg {
            let norm = schemas::nfkc_ident(kwarg.name.as_str());
            if !checker.ident_seen.insert(norm) {
                checker
                    .out
                    .push(symtable_decls::span_of(kwarg.name.range()));
            }
            if let Some(ann) = &kwarg.annotation {
                checker.expr_stack.push(ExprCheckWork::Annotation(ann));
            }
        }
    }
    if let Some(added) = checker.expr_stack.get_mut(base..) {
        added.reverse();
    }
}

/// Validate one walrus (`:=`) target against active walrus and comprehension rules.
fn check_named_expr<'ast>(checker: &mut SymtableChecker<'ast, '_>, named: &'ast ExprNamed) {
    if checker.walrus == WalrusRule::Forbidden {
        checker.out.push(symtable_decls::span_of(named.range()));
    } else if let Expr::Name(target) = named.target.as_ref() {
        let norm = schemas::nfkc_ident(target.id.as_str());
        for targets in &checker.comp_targets {
            if symtable_decls::has_name(targets, norm.as_ref()) == Flag::Raised {
                checker.out.push(symtable_decls::span_of(target.range()));
                break;
            }
        }
    } else {
        // Non-identifier walrus targets are already rejected by the parser.
    }
    checker.expr_stack.push(ExprCheckWork::Expr(&named.value));
}

/// Queue child expressions of non-binding compound expression variants onto `checker.expr_stack`.
fn push_compound_expr<'ast>(checker: &mut SymtableChecker<'ast, '_>, expr: &'ast Expr) {
    match expr {
        Expr::BoolOp(op) => checker
            .expr_stack
            .extend(op.values.iter().rev().map(ExprCheckWork::Expr)),
        Expr::BinOp(op) => {
            checker.expr_stack.push(ExprCheckWork::Expr(&op.right));
            checker.expr_stack.push(ExprCheckWork::Expr(&op.left));
        }
        Expr::UnaryOp(op) => checker.expr_stack.push(ExprCheckWork::Expr(&op.operand)),
        Expr::If(cond) => {
            checker.expr_stack.push(ExprCheckWork::Expr(&cond.orelse));
            checker.expr_stack.push(ExprCheckWork::Expr(&cond.body));
            checker.expr_stack.push(ExprCheckWork::Expr(&cond.test));
        }
        Expr::Dict(dict) => {
            for item in dict.items.iter().rev() {
                checker.expr_stack.push(ExprCheckWork::Expr(&item.value));
                if let Some(key) = &item.key {
                    checker.expr_stack.push(ExprCheckWork::Expr(key));
                }
            }
        }
        Expr::Set(set_expr) => checker
            .expr_stack
            .extend(set_expr.elts.iter().rev().map(ExprCheckWork::Expr)),
        Expr::List(list) => checker
            .expr_stack
            .extend(list.elts.iter().rev().map(ExprCheckWork::Expr)),
        Expr::Tuple(tup) => checker
            .expr_stack
            .extend(tup.elts.iter().rev().map(ExprCheckWork::Expr)),
        Expr::Await(aw) => checker.expr_stack.push(ExprCheckWork::Expr(&aw.value)),
        Expr::Yield(y) => {
            if let Some(val) = &y.value {
                checker.expr_stack.push(ExprCheckWork::Expr(val));
            }
        }
        Expr::YieldFrom(yf) => checker.expr_stack.push(ExprCheckWork::Expr(&yf.value)),
        Expr::Compare(cmp) => checker
            .expr_stack
            .extend(cmp.operands.iter().rev().map(ExprCheckWork::Expr)),
        Expr::Attribute(attr) => checker.expr_stack.push(ExprCheckWork::Expr(&attr.value)),
        Expr::Subscript(sub) => {
            checker.expr_stack.push(ExprCheckWork::Expr(&sub.slice));
            checker.expr_stack.push(ExprCheckWork::Expr(&sub.value));
        }
        Expr::Starred(st) => checker.expr_stack.push(ExprCheckWork::Expr(&st.value)),
        Expr::Slice(sl) => {
            if let Some(step) = &sl.step {
                checker.expr_stack.push(ExprCheckWork::Expr(step));
            }
            if let Some(hi) = &sl.upper {
                checker.expr_stack.push(ExprCheckWork::Expr(hi));
            }
            if let Some(lo) = &sl.lower {
                checker.expr_stack.push(ExprCheckWork::Expr(lo));
            }
        }
        Expr::FString(fstr) => {
            let base = checker.expr_stack.len();
            for part in &fstr.value {
                if let FStringPartRef::FString(fs) = part {
                    checker.expr_stack.push(ExprCheckWork::Interp(&fs.elements));
                }
            }
            if let Some(added) = checker.expr_stack.get_mut(base..) {
                added.reverse();
            }
        }
        Expr::TString(tstr) => {
            let base = checker.expr_stack.len();
            for ts in &tstr.value {
                checker.expr_stack.push(ExprCheckWork::Interp(&ts.elements));
            }
            if let Some(added) = checker.expr_stack.get_mut(base..) {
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

/// Queue a comprehension's first iter and deferred inner frame onto `checker.expr_stack`.
fn queue_comprehension<'ast>(
    checker: &mut SymtableChecker<'ast, '_>,
    generators: &'ast [Comprehension],
    elts: CompElts<'ast>,
) {
    if let Some((first, rest)) = generators.split_first() {
        checker.expr_stack.push(ExprCheckWork::EnterComp {
            generators,
            first,
            rest,
            elts,
        });
        checker.expr_stack.push(ExprCheckWork::Expr(&first.iter));
    }
}

/// Push local comprehension targets onto `checker.comp_targets` and queue inner comprehension work.
fn enter_comp<'ast>(
    checker: &mut SymtableChecker<'ast, '_>,
    generators: &'ast [Comprehension],
    first: &'ast Comprehension,
    rest: &'ast [Comprehension],
    elts: CompElts<'ast>,
) {
    let mut local_targets = FxHashSet::with_hasher(FxBuildHasher);
    for comp in generators {
        checker.check_bare_starred(&comp.target);
        symtable_decls::collect_target_names(&comp.target, &mut local_targets);
    }
    checker.comp_targets.push(local_targets);
    checker.expr_stack.push(ExprCheckWork::PopCompTargets);
    let base = checker.expr_stack.len();
    checker.expr_stack.push(ExprCheckWork::Expr(&first.target));
    for cond in &first.ifs {
        checker.expr_stack.push(ExprCheckWork::Expr(cond));
    }
    for comp in rest {
        checker.expr_stack.push(ExprCheckWork::CompClause(comp));
    }
    match elts {
        CompElts::Single(elt) => checker.expr_stack.push(ExprCheckWork::Expr(elt)),
        CompElts::KeyValue(key, val) => {
            checker.expr_stack.push(ExprCheckWork::Expr(key));
            checker.expr_stack.push(ExprCheckWork::Expr(val));
        }
    }
    if let Some(added) = checker.expr_stack.get_mut(base..) {
        added.reverse();
    }
}

/// Drain `checker.expr_stack` iteratively down to `base` without any native-stack recursion.
fn drain_expr_to(checker: &mut SymtableChecker<'_, '_>, base: usize) {
    while checker.expr_stack.len() > base {
        let Some(work) = checker.expr_stack.pop() else {
            break;
        };
        match work {
            ExprCheckWork::Expr(expr) => match expr {
                Expr::Named(named) => check_named_expr(checker, named),
                Expr::Call(call) => {
                    check_and_queue_arguments(checker, &call.arguments);
                    checker.expr_stack.push(ExprCheckWork::Expr(&call.func));
                }
                Expr::Lambda(lam) => {
                    checker
                        .expr_stack
                        .push(ExprCheckWork::EnterLambdaBody(&lam.body));
                    if let Some(params) = &lam.parameters {
                        check_and_queue_parameters(checker, params);
                    }
                }
                Expr::ListComp(comp) => {
                    queue_comprehension(checker, &comp.generators, CompElts::Single(&comp.elt));
                }
                Expr::SetComp(comp) => {
                    queue_comprehension(checker, &comp.generators, CompElts::Single(&comp.elt));
                }
                Expr::Generator(comp) => {
                    queue_comprehension(checker, &comp.generators, CompElts::Single(&comp.elt));
                }
                Expr::DictComp(comp) => {
                    let elts = match &comp.key {
                        Some(key) => CompElts::KeyValue(key, &comp.value),
                        None => CompElts::Single(&comp.value),
                    };
                    queue_comprehension(checker, &comp.generators, elts);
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
                | Expr::TString(_) => push_compound_expr(checker, expr),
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
                let rule = if checker.future_annotations == Flag::Raised {
                    WalrusRule::Forbidden
                } else {
                    checker.walrus
                };
                let prev = checker.walrus;
                checker.walrus = rule;
                checker.expr_stack.push(ExprCheckWork::RestoreWalrus(prev));
                checker.expr_stack.push(ExprCheckWork::Expr(expr));
            }
            ExprCheckWork::RestoreWalrus(prev) => checker.walrus = prev,
            ExprCheckWork::EnterLambdaBody(body) => {
                let saved = std::mem::take(&mut checker.comp_targets);
                checker.expr_stack.push(ExprCheckWork::RestoreComps(saved));
                checker.expr_stack.push(ExprCheckWork::Expr(body));
            }
            ExprCheckWork::RestoreComps(saved) => checker.comp_targets = saved,
            ExprCheckWork::EnterComp {
                generators,
                first,
                rest,
                elts,
            } => enter_comp(checker, generators, first, rest, elts),
            ExprCheckWork::PopCompTargets => {
                let popped = checker.comp_targets.pop();
                debug_assert!(popped.is_some(), "matching comprehension target frame");
            }
            ExprCheckWork::CompClause(comp) => {
                checker
                    .expr_stack
                    .extend(comp.ifs.iter().rev().map(ExprCheckWork::Expr));
                checker.expr_stack.push(ExprCheckWork::Expr(&comp.target));
                checker.expr_stack.push(ExprCheckWork::Expr(&comp.iter));
            }
            ExprCheckWork::Interp(elements) => push_interp_elements(checker, elements),
        }
    }
}

/// Iteratively validate one expression under the active `checker.walrus` rule.
pub(super) fn check_expr<'ast>(checker: &mut SymtableChecker<'ast, '_>, expr: &'ast Expr) {
    if is_leaf_expr(expr) == Flag::Raised {
        return;
    }
    let base = checker.expr_stack.len();
    checker.expr_stack.push(ExprCheckWork::Expr(expr));
    drain_expr_to(checker, base);
}

/// Iteratively validate one expression under an explicit temporary `WalrusRule`.
pub(super) fn check_expr_with_walrus<'ast>(
    checker: &mut SymtableChecker<'ast, '_>,
    expr: &'ast Expr,
    rule: WalrusRule,
) {
    if is_leaf_expr(expr) == Flag::Raised {
        return;
    }
    let prev = checker.walrus;
    checker.walrus = rule;
    let base = checker.expr_stack.len();
    checker.expr_stack.push(ExprCheckWork::RestoreWalrus(prev));
    checker.expr_stack.push(ExprCheckWork::Expr(expr));
    drain_expr_to(checker, base);
}

/// Iteratively validate one annotation expression under PEP 563 walrus rules.
pub(super) fn check_annotation<'ast>(checker: &mut SymtableChecker<'ast, '_>, expr: &'ast Expr) {
    if is_leaf_expr(expr) == Flag::Raised {
        return;
    }
    let base = checker.expr_stack.len();
    checker.expr_stack.push(ExprCheckWork::Annotation(expr));
    drain_expr_to(checker, base);
}

/// Check function parameters for duplicates and iteratively check defaults/annotations.
pub(super) fn check_parameters<'ast>(
    checker: &mut SymtableChecker<'ast, '_>,
    params: &'ast Parameters,
) {
    let base = checker.expr_stack.len();
    check_and_queue_parameters(checker, params);
    drain_expr_to(checker, base);
}

/// Check call or class-base arguments for duplicate keyword names and iteratively check values.
pub(super) fn check_arguments<'ast>(
    checker: &mut SymtableChecker<'ast, '_>,
    args: &'ast Arguments,
) {
    let base = checker.expr_stack.len();
    check_and_queue_arguments(checker, args);
    drain_expr_to(checker, base);
}
