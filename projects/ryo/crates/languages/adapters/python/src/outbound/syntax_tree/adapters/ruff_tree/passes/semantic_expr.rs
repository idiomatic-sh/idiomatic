//! Iterative expression, comprehension, and parameter traversal helpers for `SemanticDriver`.

mod params;

use super::super::types::IdentSlice;
use super::semantic_driver::SemanticDriver;
use super::semantic_types::{
    self, ArenaBindingKind, ArenaHandleError, ArenaScopeKind, DeferredExpr, DeferredScopePolicy,
    OccSite,
};
use ruff_python_ast::{
    Arguments, Comprehension, Expr, ExprLambda, FStringPartRef, InterpolatedStringElement,
    NodeKind as RuffNodeKind, Parameters, PythonVersion,
};
use ruff_python_semantic::{BindingFlags, ScopeId, SemanticModelFlags};
use ruff_text_size::{Ranged as _, TextRange};
use ryo_language::Flag;

pub(super) use self::params::{bind_parameters, bind_type_params};

/// Element expression(s) evaluated inside a comprehension or generator scope.
#[derive(Clone, Copy)]
enum CompElements<'ast> {
    /// Single element expression (`[elt ...]`, `{elt ...}`, `(elt ...)`).
    Single(&'ast Expr),
    /// Dictionary comprehension with both key and value expressions.
    DictKeyValue(&'ast Expr, &'ast Expr),
    /// Dictionary comprehension with value expression only.
    DictValueOnly(&'ast Expr),
}

/// Copyable subset of [`ArenaBindingKind`] used by assignment, loop, with-item, and annotation targets.
#[derive(Clone, Copy)]
pub(super) enum TargetBindingKind {
    /// Ordinary assignment target (`x = ...`, `x += ...`, `x: T = ...`).
    Assignment,
    /// `for` loop or comprehension target variable.
    LoopVar,
    /// `with ... as target` variable.
    WithItemVar,
    /// Value-less annotation target (`x: T`).
    Annotation,
}

impl TargetBindingKind {
    /// Convert into the corresponding [`ArenaBindingKind`].
    const fn into_binding_kind(self) -> ArenaBindingKind {
        match self {
            Self::Assignment => ArenaBindingKind::Assignment,
            Self::LoopVar => ArenaBindingKind::LoopVar,
            Self::WithItemVar => ArenaBindingKind::WithItemVar,
            Self::Annotation => ArenaBindingKind::Annotation,
        }
    }
}

/// Whether a comprehension creates a separate function scope (and thus captures `__class__`
/// when directly inside a class body) or is inlined under PEP 709 (Python 3.12+).
#[derive(Clone, Copy, PartialEq, Eq)]
enum CompClassCellPolicy {
    /// Generator expression or async comprehension: always runs in its own function scope.
    AlwaysCell,
    /// Synchronous list/set/dict comprehension: separate scope on `< 3.12`, inlined on `>= 3.12`.
    PrePep709Only,
}

/// Explicit heap worklist item driving iterative expression, target, annotation, and comprehension traversal.
enum ExprWork<'ast> {
    /// Visit one expression in value/load context.
    Expr(&'ast Expr),
    /// Visit one assignment/loop/with/annotation target expression.
    Target(&'ast Expr, TargetBindingKind),
    /// Visit one annotation expression (eagerly or deferred under PEP 563 / `.pyi`).
    Annotation(&'ast Expr, DeferredScopePolicy),
    /// Restore `driver.string_ann_policy` after finishing an eager annotation expression.
    RestoreStringAnnPolicy(DeferredScopePolicy),
    /// Record one scope-span region in the active AST origin.
    RecordRegion(TextRange, ScopeId),
    /// Push a `Generator` scope (with optional `DunderClassCell` when inside a class body)
    /// after `first.iter` finishes, then visit remaining clauses and elements.
    EnterCompScope {
        /// Full source span of the comprehension/generator expression.
        range: TextRange,
        /// Whether this comprehension receives an implicit `__class__` cell inside a class body.
        cell_policy: CompClassCellPolicy,
        /// First comprehension clause (`iter` already visited in enclosing scope).
        first: &'ast Comprehension,
        /// Trailing comprehension clauses evaluated inside the `Generator` scope.
        rest: &'ast [Comprehension],
        /// Element expression(s) evaluated inside the `Generator` scope.
        elts: CompElements<'ast>,
    },
    /// Pop the active lexical scope on comprehension exit.
    PopScope,
    /// Finish binding a `lambda`'s parameters and queuing its deferred body after defaults finish.
    FinishLambda(&'ast ExprLambda, ScopeId),
    /// Bind a walrus target (`x := value`) after its RHS expression finishes.
    BindNamedTarget(&'ast Expr),
    /// Visit interpolated f-string / t-string elements and nested format specs iteratively.
    Interp(&'ast [InterpolatedStringElement]),
}

/// Queue call or class arguments onto `stack` in exact forward evaluation order.
fn push_arguments<'ast>(args: &'ast Arguments, stack: &mut Vec<ExprWork<'ast>>) {
    for kw in args.keywords.iter().rev() {
        stack.push(ExprWork::Expr(&kw.value));
    }
    for arg in args.args.iter().rev() {
        stack.push(ExprWork::Expr(arg));
    }
}

/// Queue one trailing comprehension clause onto `stack` in forward evaluation order.
fn push_comp_clause<'ast>(
    gen_scope: ScopeId,
    comp: &'ast Comprehension,
    stack: &mut Vec<ExprWork<'ast>>,
) {
    stack.push(ExprWork::RecordRegion(comp.range(), gen_scope));
    stack.push(ExprWork::Expr(&comp.iter));
    stack.push(ExprWork::Target(&comp.target, TargetBindingKind::LoopVar));
    for cond in &comp.ifs {
        stack.push(ExprWork::Expr(cond));
    }
}

/// Queue interpolated string elements onto `stack` in reverse LIFO order.
fn push_interp_elements<'ast>(
    elements: &'ast [InterpolatedStringElement],
    stack: &mut Vec<ExprWork<'ast>>,
) {
    for elt in elements.iter().rev() {
        if let InterpolatedStringElement::Interpolation(interp) = elt {
            if let Some(spec) = &interp.format_spec {
                stack.push(ExprWork::Interp(&spec.elements));
            }
            stack.push(ExprWork::Expr(&interp.expression));
        }
    }
}

/// Queue a comprehension's inner target, filters, trailing clauses, and elements after entering `gen_scope`.
fn push_comp_body<'ast>(
    gen_scope: ScopeId,
    first: &'ast Comprehension,
    rest: &'ast [Comprehension],
    elts: CompElements<'ast>,
    stack: &mut Vec<ExprWork<'ast>>,
) {
    stack.push(ExprWork::PopScope);
    let base = stack.len();
    stack.push(ExprWork::RecordRegion(first.target.range(), gen_scope));
    stack.push(ExprWork::Target(&first.target, TargetBindingKind::LoopVar));
    for cond in &first.ifs {
        stack.push(ExprWork::RecordRegion(cond.range(), gen_scope));
        stack.push(ExprWork::Expr(cond));
    }
    for comp in rest {
        push_comp_clause(gen_scope, comp, stack);
    }
    match elts {
        CompElements::Single(elt) => {
            stack.push(ExprWork::RecordRegion(elt.range(), gen_scope));
            stack.push(ExprWork::Expr(elt));
        }
        CompElements::DictKeyValue(key, value) => {
            stack.push(ExprWork::RecordRegion(key.range(), gen_scope));
            stack.push(ExprWork::RecordRegion(value.range(), gen_scope));
            stack.push(ExprWork::Expr(key));
            stack.push(ExprWork::Expr(value));
        }
        CompElements::DictValueOnly(value) => {
            stack.push(ExprWork::RecordRegion(value.range(), gen_scope));
            stack.push(ExprWork::Expr(value));
        }
    }
    if let Some(added) = stack.get_mut(base..) {
        added.reverse();
    }
}

/// Queue child expressions of compound non-binding Python expressions onto `stack`.
fn push_compound_expr<'ast>(expr: &'ast Expr, stack: &mut Vec<ExprWork<'ast>>) {
    match expr {
        Expr::BoolOp(op) => stack.extend(op.values.iter().rev().map(ExprWork::Expr)),
        Expr::BinOp(op) => {
            stack.push(ExprWork::Expr(&op.right));
            stack.push(ExprWork::Expr(&op.left));
        }
        Expr::UnaryOp(op) => stack.push(ExprWork::Expr(&op.operand)),
        Expr::If(cond) => {
            stack.push(ExprWork::Expr(&cond.orelse));
            stack.push(ExprWork::Expr(&cond.body));
            stack.push(ExprWork::Expr(&cond.test));
        }
        Expr::Dict(dict) => {
            for item in dict.items.iter().rev() {
                stack.push(ExprWork::Expr(&item.value));
                if let Some(key) = &item.key {
                    stack.push(ExprWork::Expr(key));
                }
            }
        }
        Expr::Set(set_expr) => stack.extend(set_expr.elts.iter().rev().map(ExprWork::Expr)),
        Expr::List(list) => stack.extend(list.elts.iter().rev().map(ExprWork::Expr)),
        Expr::Tuple(tup) => stack.extend(tup.elts.iter().rev().map(ExprWork::Expr)),
        Expr::Await(await_expr) => stack.push(ExprWork::Expr(&await_expr.value)),
        Expr::Yield(yield_expr) => {
            if let Some(val) = &yield_expr.value {
                stack.push(ExprWork::Expr(val));
            }
        }
        Expr::YieldFrom(yield_from) => stack.push(ExprWork::Expr(&yield_from.value)),
        Expr::Compare(cmp) => stack.extend(cmp.operands.iter().rev().map(ExprWork::Expr)),
        Expr::Call(call) => {
            push_arguments(&call.arguments, stack);
            stack.push(ExprWork::Expr(&call.func));
        }
        Expr::FString(fstr) => {
            let base = stack.len();
            for part in &fstr.value {
                if let FStringPartRef::FString(fs) = part {
                    stack.push(ExprWork::Interp(&fs.elements));
                }
            }
            if let Some(added) = stack.get_mut(base..) {
                added.reverse();
            }
        }
        Expr::TString(tstr) => {
            let base = stack.len();
            for ts in &tstr.value {
                stack.push(ExprWork::Interp(&ts.elements));
            }
            if let Some(added) = stack.get_mut(base..) {
                added.reverse();
            }
        }
        Expr::Attribute(attr) => stack.push(ExprWork::Expr(&attr.value)),
        Expr::Subscript(sub) => {
            stack.push(ExprWork::Expr(&sub.slice));
            stack.push(ExprWork::Expr(&sub.value));
        }
        Expr::Starred(starred) => stack.push(ExprWork::Expr(&starred.value)),
        Expr::Slice(slice) => {
            if let Some(step) = &slice.step {
                stack.push(ExprWork::Expr(step));
            }
            if let Some(hi) = &slice.upper {
                stack.push(ExprWork::Expr(hi));
            }
            if let Some(lo) = &slice.lower {
                stack.push(ExprWork::Expr(lo));
            }
        }
        Expr::Name(_)
        | Expr::Lambda(_)
        | Expr::ListComp(_)
        | Expr::SetComp(_)
        | Expr::DictComp(_)
        | Expr::Generator(_)
        | Expr::Named(_)
        | Expr::StringLiteral(_)
        | Expr::BytesLiteral(_)
        | Expr::NumberLiteral(_)
        | Expr::BooleanLiteral(_)
        | Expr::NoneLiteral(_)
        | Expr::EllipsisLiteral(_)
        | Expr::IpyEscapeCommand(_) => {}
    }
}

/// Determine the `__class__` cell policy for a list/set/dict comprehension.
fn comp_cell_policy(generators: &[Comprehension]) -> CompClassCellPolicy {
    if generators.iter().any(|clause| clause.is_async) {
        CompClassCellPolicy::AlwaysCell
    } else {
        CompClassCellPolicy::PrePep709Only
    }
}

/// Queue a comprehension or walrus expression onto `stack`.
fn push_scoped_expr<'ast>(expr: &'ast Expr, stack: &mut Vec<ExprWork<'ast>>) {
    match expr {
        Expr::ListComp(comp) => {
            if let Some((first, rest)) = comp.generators.split_first() {
                stack.push(ExprWork::EnterCompScope {
                    range: comp.range(),
                    cell_policy: comp_cell_policy(&comp.generators),
                    first,
                    rest,
                    elts: CompElements::Single(&comp.elt),
                });
                stack.push(ExprWork::Expr(&first.iter));
            }
        }
        Expr::SetComp(comp) => {
            if let Some((first, rest)) = comp.generators.split_first() {
                stack.push(ExprWork::EnterCompScope {
                    range: comp.range(),
                    cell_policy: comp_cell_policy(&comp.generators),
                    first,
                    rest,
                    elts: CompElements::Single(&comp.elt),
                });
                stack.push(ExprWork::Expr(&first.iter));
            }
        }
        Expr::DictComp(comp) => {
            if let Some((first, rest)) = comp.generators.split_first() {
                let elts = match &comp.key {
                    Some(key_expr) => CompElements::DictKeyValue(key_expr, &comp.value),
                    None => CompElements::DictValueOnly(&comp.value),
                };
                stack.push(ExprWork::EnterCompScope {
                    range: comp.range(),
                    cell_policy: comp_cell_policy(&comp.generators),
                    first,
                    rest,
                    elts,
                });
                stack.push(ExprWork::Expr(&first.iter));
            }
        }
        Expr::Generator(comp) => {
            if let Some((first, rest)) = comp.generators.split_first() {
                stack.push(ExprWork::EnterCompScope {
                    range: comp.range(),
                    cell_policy: CompClassCellPolicy::AlwaysCell,
                    first,
                    rest,
                    elts: CompElements::Single(&comp.elt),
                });
                stack.push(ExprWork::Expr(&first.iter));
            }
        }
        Expr::Named(named) => {
            stack.push(ExprWork::BindNamedTarget(&named.target));
            stack.push(ExprWork::Expr(&named.value));
        }
        Expr::Name(_)
        | Expr::Attribute(_)
        | Expr::Lambda(_)
        | Expr::StringLiteral(_)
        | Expr::BoolOp(_)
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
        | Expr::Call(_)
        | Expr::FString(_)
        | Expr::TString(_)
        | Expr::Subscript(_)
        | Expr::Starred(_)
        | Expr::Slice(_)
        | Expr::BytesLiteral(_)
        | Expr::NumberLiteral(_)
        | Expr::BooleanLiteral(_)
        | Expr::NoneLiteral(_)
        | Expr::EllipsisLiteral(_)
        | Expr::IpyEscapeCommand(_) => {}
    }
}

/// Handle one popped `ExprWork::Expr` item.
fn step_expr<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    expr: &'ast Expr,
    stack: &mut Vec<ExprWork<'ast>>,
) -> Result<(), ArenaHandleError> {
    match expr {
        Expr::Name(name) => {
            let key = semantic_types::scoped_span(driver.origin, name.range());
            params::visit_name_expr(driver, name, key)?;
        }
        Expr::Lambda(lam) => {
            let enclosing_scope = driver.arena.scope_id;
            stack.push(ExprWork::FinishLambda(lam, enclosing_scope));
            if let Some(params) = &lam.parameters {
                params::push_param_defaults_and_annotations(
                    params,
                    DeferredScopePolicy::Standard,
                    enclosing_scope,
                    enclosing_scope,
                    stack,
                );
            }
        }
        Expr::ListComp(_)
        | Expr::SetComp(_)
        | Expr::DictComp(_)
        | Expr::Generator(_)
        | Expr::Named(_) => push_scoped_expr(expr, stack),
        Expr::StringLiteral(lit) => params::handle_string_literal(driver, lit),
        Expr::Attribute(_)
        | Expr::BoolOp(_)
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
        | Expr::Call(_)
        | Expr::FString(_)
        | Expr::TString(_)
        | Expr::Subscript(_)
        | Expr::Starred(_)
        | Expr::Slice(_) => push_compound_expr(expr, stack),
        Expr::BytesLiteral(_)
        | Expr::NumberLiteral(_)
        | Expr::BooleanLiteral(_)
        | Expr::NoneLiteral(_)
        | Expr::EllipsisLiteral(_)
        | Expr::IpyEscapeCommand(_) => {}
    }
    Ok(())
}

/// Handle one popped `ExprWork::Target` item.
fn step_target<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    target: &'ast Expr,
    kind: TargetBindingKind,
    stack: &mut Vec<ExprWork<'ast>>,
) -> Result<(), ArenaHandleError> {
    match target {
        Expr::Name(name) => {
            let scope = driver.arena.scope_id;
            driver.bind_in_scope(
                scope,
                IdentSlice(name.id.as_str()),
                name.range(),
                kind.into_binding_kind(),
                BindingFlags::empty(),
                OccSite {
                    range: name.range(),
                    kind: RuffNodeKind::ExprName,
                },
            )?;
        }
        Expr::Attribute(attr) => stack.push(ExprWork::Expr(&attr.value)),
        Expr::Subscript(sub) => {
            stack.push(ExprWork::Expr(&sub.slice));
            stack.push(ExprWork::Expr(&sub.value));
        }
        Expr::Tuple(tup) => {
            stack.extend(tup.elts.iter().rev().map(|elt| ExprWork::Target(elt, kind)));
        }
        Expr::List(list) => {
            stack.extend(
                list.elts
                    .iter()
                    .rev()
                    .map(|elt| ExprWork::Target(elt, kind)),
            );
        }
        Expr::Starred(starred) => stack.push(ExprWork::Target(&starred.value, kind)),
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
        | Expr::StringLiteral(_)
        | Expr::BytesLiteral(_)
        | Expr::NumberLiteral(_)
        | Expr::BooleanLiteral(_)
        | Expr::NoneLiteral(_)
        | Expr::EllipsisLiteral(_)
        | Expr::Slice(_)
        | Expr::IpyEscapeCommand(_) => stack.push(ExprWork::Expr(target)),
    }
    Ok(())
}

/// Bind a walrus target (`Expr::Named`) in the nearest non-generator enclosing scope.
fn bind_named_target<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    target: &'ast Expr,
) -> Result<(), ArenaHandleError> {
    let mut target_scope = driver.arena.scope_id;
    for sid in driver.arena.ancestor_ids(driver.arena.scope_id) {
        if !matches!(
            driver.arena.scope_kind(sid)?,
            ArenaScopeKind::Generator | ArenaScopeKind::DunderClassCell
        ) {
            target_scope = sid;
            break;
        }
    }
    if let Expr::Name(name) = target {
        driver.bind_in_scope(
            target_scope,
            IdentSlice(name.id.as_str()),
            name.range(),
            ArenaBindingKind::NamedExprAssignment,
            BindingFlags::empty(),
            OccSite {
                range: name.range(),
                kind: RuffNodeKind::ExprName,
            },
        )?;
    }
    Ok(())
}

/// Drain an iterative [`ExprWork`] stack without any native-stack recursion.
fn run_expr_worklist<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    stack: &mut Vec<ExprWork<'ast>>,
) -> Result<(), ArenaHandleError> {
    while let Some(work) = stack.pop() {
        match work {
            ExprWork::Expr(expr) => step_expr(driver, expr, stack)?,
            ExprWork::Target(target, kind) => step_target(driver, target, kind, stack)?,
            ExprWork::Annotation(expr, policy) => {
                if driver.arena.future_annotations_or_stub() == Flag::Raised
                    && driver.arena.in_typing_only_annotation() == Flag::Lowered
                {
                    driver.deferred_exprs.push(DeferredExpr {
                        expr,
                        snapshot: driver.arena.snapshot(),
                        origin: driver.origin,
                        extra_flags: SemanticModelFlags::TYPING_ONLY_ANNOTATION,
                        scope_policy: policy,
                    });
                } else {
                    let prev = driver.string_ann_policy;
                    driver.string_ann_policy = policy;
                    stack.push(ExprWork::RestoreStringAnnPolicy(prev));
                    stack.push(ExprWork::Expr(expr));
                }
            }
            ExprWork::RestoreStringAnnPolicy(prev) => driver.string_ann_policy = prev,
            ExprWork::RecordRegion(range, scope_id) => driver.record_scope_region(range, scope_id),
            ExprWork::EnterCompScope {
                range,
                cell_policy,
                first,
                rest,
                elts,
            } => {
                let eligible = cell_policy == CompClassCellPolicy::AlwaysCell
                    || driver.arena.target_version < PythonVersion::PY312;
                if eligible
                    && params::needs_dunder_class_cell(driver, driver.arena.scope_id)?
                        == Flag::Raised
                {
                    params::push_dunder_class_cell(driver, range)?;
                    stack.push(ExprWork::PopScope);
                }
                let gen_scope = driver.arena.push_scope(ArenaScopeKind::Generator);
                push_comp_body(gen_scope, first, rest, elts, stack);
            }
            ExprWork::PopScope => driver.arena.pop_scope()?,
            ExprWork::FinishLambda(lam, enclosing_scope) => {
                params::finish_lambda(driver, lam, enclosing_scope)?;
            }
            ExprWork::BindNamedTarget(target) => bind_named_target(driver, target)?,
            ExprWork::Interp(elements) => push_interp_elements(elements, stack),
        }
    }
    Ok(())
}

/// Iteratively visit an assignment/loop/with target expression.
pub(super) fn visit_target<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    root: &'ast Expr,
    kind: TargetBindingKind,
) -> Result<(), ArenaHandleError> {
    if let Expr::Name(name) = root {
        let scope = driver.arena.scope_id;
        return driver.bind_in_scope(
            scope,
            IdentSlice(name.id.as_str()),
            name.range(),
            kind.into_binding_kind(),
            BindingFlags::empty(),
            OccSite {
                range: name.range(),
                kind: RuffNodeKind::ExprName,
            },
        );
    }
    let mut stack = vec![ExprWork::Target(root, kind)];
    run_expr_worklist(driver, &mut stack)
}

/// Visit parameter defaults (eager) and annotations (eager or deferred under PEP 563 / `.pyi`).
pub(super) fn visit_param_defaults_and_annotations<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    params: &'ast Parameters,
    policy: DeferredScopePolicy,
    enclosing_scope: ScopeId,
) -> Result<(), ArenaHandleError> {
    let header_scope = driver.arena.scope_id;
    let mut stack = Vec::new();
    params::push_param_defaults_and_annotations(
        params,
        policy,
        header_scope,
        enclosing_scope,
        &mut stack,
    );
    run_expr_worklist(driver, &mut stack)
}

/// Iteratively visit a type annotation expression eagerly or defer under PEP 563 / `.pyi`.
pub(super) fn visit_annotation<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    expr: &'ast Expr,
    policy: DeferredScopePolicy,
) -> Result<(), ArenaHandleError> {
    let mut stack = vec![ExprWork::Annotation(expr, policy)];
    run_expr_worklist(driver, &mut stack)
}

/// Iteratively visit call or class arguments.
pub(super) fn visit_arguments<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    args: &'ast Arguments,
) -> Result<(), ArenaHandleError> {
    if args.args.is_empty() && args.keywords.is_empty() {
        return Ok(());
    }
    let mut stack = Vec::with_capacity(args.args.len() + args.keywords.len());
    push_arguments(args, &mut stack);
    run_expr_worklist(driver, &mut stack)
}

/// Iteratively visit one Python expression with zero native-stack recursion.
pub(super) fn visit_expr<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    expr: &'ast Expr,
) -> Result<(), ArenaHandleError> {
    match expr {
        Expr::Name(name) => {
            let key = semantic_types::scoped_span(driver.origin, name.range());
            params::visit_name_expr(driver, name, key)
        }
        Expr::StringLiteral(lit) => {
            params::handle_string_literal(driver, lit);
            Ok(())
        }
        Expr::BytesLiteral(_)
        | Expr::NumberLiteral(_)
        | Expr::BooleanLiteral(_)
        | Expr::NoneLiteral(_)
        | Expr::EllipsisLiteral(_)
        | Expr::IpyEscapeCommand(_) => Ok(()),
        Expr::Attribute(_)
        | Expr::BoolOp(_)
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
        | Expr::Subscript(_)
        | Expr::Starred(_)
        | Expr::List(_)
        | Expr::Tuple(_)
        | Expr::Slice(_)
        | Expr::Named(_) => {
            let mut stack = vec![ExprWork::Expr(expr)];
            run_expr_worklist(driver, &mut stack)
        }
    }
}
