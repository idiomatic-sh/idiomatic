//! Expression, comprehension, and parameter traversal helpers for `SemanticDriver`.

use super::super::types::{AnnotationLookup, AnnotationOrigin, IdentSlice, ScopedSpan, SpanKey};
use super::annotations;
use super::semantic_driver::SemanticDriver;
use super::semantic_types::{
    self, DeferredBody, DeferredExpr, DeferredScopePolicy, FunctionRead, OccResolution, OptBinding,
    RecordedOcc,
};
use ruff_python_ast::{
    Arguments, Comprehension, Expr, ExprName, FStringPartRef, InterpolatedStringElement,
    Parameters, TypeParam, TypeParams,
};
use ruff_python_semantic::{
    BindingFlags, BindingKind, GeneratorKind, ScopeKind, SemanticModelFlags,
};
use ruff_text_size::Ranged as _;
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;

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

/// Visit an assignment/loop/with target expression.
pub(super) fn visit_target<'ast>(
    driver: &mut SemanticDriver<'ast>,
    target: &'ast Expr,
    kind: BindingKind<'ast>,
) {
    driver.record_scope(target.range());
    match target {
        Expr::Name(name) => {
            let scope = driver.semantic.scope_id;
            driver.bind_in_scope(
                scope,
                IdentSlice(name.id.as_str()),
                name.range(),
                kind,
                BindingFlags::empty(),
                name.range(),
            );
        }
        Expr::Attribute(attr) => visit_expr(driver, &attr.value),
        Expr::Subscript(sub) => {
            visit_expr(driver, &sub.value);
            visit_expr(driver, &sub.slice);
        }
        Expr::Tuple(tup) => {
            for elt in &tup.elts {
                visit_target(driver, elt, kind.clone());
            }
        }
        Expr::List(list) => {
            for elt in &list.elts {
                visit_target(driver, elt, kind.clone());
            }
        }
        Expr::Starred(starred) => visit_target(driver, &starred.value, kind),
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
        | Expr::IpyEscapeCommand(_) => visit_expr(driver, target),
    }
}

/// Bind PEP 695 type parameters in the current `ScopeKind::Type` and defer bounds/defaults.
pub(super) fn bind_type_params<'ast>(driver: &mut SemanticDriver<'ast>, params: &'ast TypeParams) {
    let scope = driver.semantic.scope_id;
    for tp in &params.type_params {
        match tp {
            TypeParam::TypeVar(tv) => {
                driver.bind_in_scope(
                    scope,
                    IdentSlice(tv.name.as_str()),
                    tv.name.range(),
                    BindingKind::TypeParam,
                    BindingFlags::empty(),
                    tv.range(),
                );
                if let Some(bound) = &tv.bound {
                    driver.defer_type_param_expr(bound);
                }
                if let Some(default) = &tv.default {
                    driver.defer_type_param_expr(default);
                }
            }
            TypeParam::ParamSpec(ps) => {
                driver.bind_in_scope(
                    scope,
                    IdentSlice(ps.name.as_str()),
                    ps.name.range(),
                    BindingKind::TypeParam,
                    BindingFlags::empty(),
                    ps.range(),
                );
                if let Some(default) = &ps.default {
                    driver.defer_type_param_expr(default);
                }
            }
            TypeParam::TypeVarTuple(tvt) => {
                driver.bind_in_scope(
                    scope,
                    IdentSlice(tvt.name.as_str()),
                    tvt.name.range(),
                    BindingKind::TypeParam,
                    BindingFlags::empty(),
                    tvt.range(),
                );
                if let Some(default) = &tvt.default {
                    driver.defer_type_param_expr(default);
                }
            }
        }
    }
}

/// Visit parameter defaults (eager) and annotations (eager or deferred under PEP 563 / `.pyi`).
pub(super) fn visit_param_defaults_and_annotations<'ast>(
    driver: &mut SemanticDriver<'ast>,
    params: &'ast Parameters,
    policy: DeferredScopePolicy,
) {
    for param in params
        .posonlyargs
        .iter()
        .chain(&params.args)
        .chain(&params.kwonlyargs)
    {
        if let Some(default) = &param.default {
            visit_expr(driver, default);
        }
        if let Some(ann) = &param.parameter.annotation {
            visit_annotation(driver, ann, policy);
        }
    }
    if let Some(vararg) = &params.vararg
        && let Some(ann) = &vararg.annotation
    {
        visit_annotation(driver, ann, policy);
    }
    if let Some(kwarg) = &params.kwarg
        && let Some(ann) = &kwarg.annotation
    {
        visit_annotation(driver, ann, policy);
    }
}

/// Bind all parameters of a `def` or `lambda` into the active function/lambda scope.
pub(super) fn bind_parameters<'ast>(driver: &mut SemanticDriver<'ast>, params: &'ast Parameters) {
    let scope = driver.semantic.scope_id;
    for param in params
        .posonlyargs
        .iter()
        .chain(&params.args)
        .chain(&params.kwonlyargs)
    {
        driver.bind_in_scope(
            scope,
            IdentSlice(param.parameter.name.as_str()),
            param.parameter.name.range(),
            BindingKind::Argument,
            BindingFlags::empty(),
            param.parameter.range(),
        );
    }
    if let Some(vararg) = &params.vararg {
        driver.bind_in_scope(
            scope,
            IdentSlice(vararg.name.as_str()),
            vararg.name.range(),
            BindingKind::Argument,
            BindingFlags::empty(),
            vararg.range(),
        );
    }
    if let Some(kwarg) = &params.kwarg {
        driver.bind_in_scope(
            scope,
            IdentSlice(kwarg.name.as_str()),
            kwarg.name.range(),
            BindingKind::Argument,
            BindingFlags::empty(),
            kwarg.range(),
        );
    }
}

/// Visit a type annotation expression eagerly or defer under PEP 563 / `.pyi`.
pub(super) fn visit_annotation<'ast>(
    driver: &mut SemanticDriver<'ast>,
    expr: &'ast Expr,
    policy: DeferredScopePolicy,
) {
    if driver.semantic.future_annotations_or_stub() && !driver.semantic.in_typing_only_annotation()
    {
        driver.deferred_exprs.push(DeferredExpr {
            expr,
            snapshot: driver.semantic.snapshot(),
            origin: driver.origin,
            extra_flags: SemanticModelFlags::TYPING_ONLY_ANNOTATION,
            scope_policy: policy,
        });
    } else {
        let prev = driver.string_ann_policy;
        driver.string_ann_policy = policy;
        visit_expr(driver, expr);
        driver.string_ann_policy = prev;
    }
}

/// Visit call or class arguments.
pub(super) fn visit_arguments<'ast>(driver: &mut SemanticDriver<'ast>, args: &'ast Arguments) {
    for arg in &args.args {
        visit_expr(driver, arg);
    }
    for kw in &args.keywords {
        visit_expr(driver, &kw.value);
    }
}

/// Visit comprehension generators (`first.iter` in enclosing scope, rest in `ScopeKind::Generator`).
fn visit_comprehension_expr<'ast>(
    driver: &mut SemanticDriver<'ast>,
    kind: GeneratorKind,
    generators: &'ast [Comprehension],
    elts: CompElements<'ast>,
) {
    if let Some((first, rest)) = generators.split_first() {
        let is_async = generators.iter().any(|comp| comp.is_async);
        visit_expr(driver, &first.iter);
        driver
            .semantic
            .push_scope(ScopeKind::Generator { kind, is_async });
        visit_target(driver, &first.target, BindingKind::LoopVar);
        for cond in &first.ifs {
            visit_expr(driver, cond);
        }
        for comp in rest {
            visit_expr(driver, &comp.iter);
            visit_target(driver, &comp.target, BindingKind::LoopVar);
            for cond in &comp.ifs {
                visit_expr(driver, cond);
            }
        }
        match elts {
            CompElements::Single(elt) => visit_expr(driver, elt),
            CompElements::DictKeyValue(key, value) => {
                visit_expr(driver, key);
                visit_expr(driver, value);
            }
            CompElements::DictValueOnly(value) => visit_expr(driver, value),
        }
        driver.semantic.pop_scope();
    }
}

/// Visit interpolated f-string / t-string elements.
fn visit_interpolated<'ast>(
    driver: &mut SemanticDriver<'ast>,
    elements: &'ast [InterpolatedStringElement],
) {
    for elt in elements {
        if let InterpolatedStringElement::Interpolation(interp) = elt {
            visit_expr(driver, &interp.expression);
            if let Some(spec) = &interp.format_spec {
                visit_interpolated(driver, &spec.elements);
            }
        }
    }
}

/// Record a read of `ExprName`, its qualified name, and any pending function-scope hoist record.
fn visit_name_expr<'ast>(
    driver: &mut SemanticDriver<'ast>,
    name: &'ast ExprName,
    expr: &'ast Expr,
    key: ScopedSpan,
) {
    let res = driver.resolve_name_load(name);
    driver.put_occ(
        key,
        RecordedOcc {
            resolution: res,
            access: BindingAccess::Read,
            use_site_reads: Flag::Lowered,
        },
    );
    driver.record_qualified(expr, key);
    if let Some(reads) = driver.function_reads.last_mut()
        && driver.semantic.current_scope().get(name.id.as_str()).is_none()
    {
        let prev_outer = match res {
            OccResolution::Binding(bid) => OptBinding::Some(bid),
            OccResolution::Builtin | OccResolution::ExternalGlobal | OccResolution::Unbound => {
                OptBinding::None
            }
        };
        reads.push(FunctionRead {
            occ_key: key,
            name: IdentSlice(name.id.as_str()),
            prev_outer,
            attr_spans: driver.active_attrs.clone(),
        });
    }
}

/// Visit compound non-binding Python expressions (operators, containers, calls, interpolations).
fn visit_compound_expr<'ast>(driver: &mut SemanticDriver<'ast>, expr: &'ast Expr) {
    match expr {
        Expr::BoolOp(op) => {
            for val in &op.values {
                visit_expr(driver, val);
            }
        }
        Expr::BinOp(op) => {
            visit_expr(driver, &op.left);
            visit_expr(driver, &op.right);
        }
        Expr::UnaryOp(op) => visit_expr(driver, &op.operand),
        Expr::If(cond) => {
            visit_expr(driver, &cond.test);
            visit_expr(driver, &cond.body);
            visit_expr(driver, &cond.orelse);
        }
        Expr::Dict(dict) => {
            for item in &dict.items {
                if let Some(key) = &item.key {
                    visit_expr(driver, key);
                }
                visit_expr(driver, &item.value);
            }
        }
        Expr::Set(set_expr) => {
            for elt in &set_expr.elts {
                visit_expr(driver, elt);
            }
        }
        Expr::List(list) => {
            for elt in &list.elts {
                visit_expr(driver, elt);
            }
        }
        Expr::Tuple(tup) => {
            for elt in &tup.elts {
                visit_expr(driver, elt);
            }
        }
        Expr::Await(await_expr) => visit_expr(driver, &await_expr.value),
        Expr::Yield(yield_expr) => {
            if let Some(val) = &yield_expr.value {
                visit_expr(driver, val);
            }
        }
        Expr::YieldFrom(yield_from) => visit_expr(driver, &yield_from.value),
        Expr::Compare(cmp) => {
            for operand in &cmp.operands {
                visit_expr(driver, operand);
            }
        }
        Expr::Call(call) => {
            visit_expr(driver, &call.func);
            visit_arguments(driver, &call.arguments);
        }
        Expr::FString(fstr) => {
            for part in &fstr.value {
                if let FStringPartRef::FString(fs) = part {
                    visit_interpolated(driver, &fs.elements);
                }
            }
        }
        Expr::TString(tstr) => {
            for ts in &tstr.value {
                visit_interpolated(driver, &ts.elements);
            }
        }
        Expr::Subscript(sub) => {
            visit_expr(driver, &sub.value);
            visit_expr(driver, &sub.slice);
        }
        Expr::Starred(starred) => visit_expr(driver, &starred.value),
        Expr::Slice(slice) => {
            if let Some(lo) = &slice.lower {
                visit_expr(driver, lo);
            }
            if let Some(hi) = &slice.upper {
                visit_expr(driver, hi);
            }
            if let Some(step) = &slice.step {
                visit_expr(driver, step);
            }
        }
        Expr::Name(_)
        | Expr::Attribute(_)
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

/// Visit comprehensions, generators, and walrus `Named` expressions.
fn visit_scoped_expr<'ast>(driver: &mut SemanticDriver<'ast>, expr: &'ast Expr) {
    match expr {
        Expr::ListComp(comp) => {
            visit_comprehension_expr(
                driver,
                GeneratorKind::ListComprehension,
                &comp.generators,
                CompElements::Single(&comp.elt),
            );
        }
        Expr::SetComp(comp) => {
            visit_comprehension_expr(
                driver,
                GeneratorKind::SetComprehension,
                &comp.generators,
                CompElements::Single(&comp.elt),
            );
        }
        Expr::DictComp(comp) => {
            let elts = match &comp.key {
                Some(key_expr) => CompElements::DictKeyValue(key_expr, &comp.value),
                None => CompElements::DictValueOnly(&comp.value),
            };
            visit_comprehension_expr(
                driver,
                GeneratorKind::DictComprehension,
                &comp.generators,
                elts,
            );
        }
        Expr::Generator(comp) => {
            visit_comprehension_expr(
                driver,
                GeneratorKind::Generator,
                &comp.generators,
                CompElements::Single(&comp.elt),
            );
        }
        Expr::Named(named) => {
            visit_expr(driver, &named.value);
            let target_scope = driver
                .semantic
                .scopes
                .ancestor_ids(driver.semantic.scope_id)
                .find(|&sid| {
                    driver
                        .semantic
                        .scopes
                        .get(sid)
                        .is_some_and(|scope| !matches!(scope.kind, ScopeKind::Generator { .. }))
                })
                .unwrap_or(driver.semantic.scope_id);
            if let Expr::Name(name) = named.target.as_ref() {
                driver.bind_in_scope(
                    target_scope,
                    IdentSlice(name.id.as_str()),
                    name.range(),
                    BindingKind::NamedExprAssignment,
                    BindingFlags::empty(),
                    name.range(),
                );
                driver.record_init_in_scope(
                    target_scope,
                    IdentSlice(name.id.as_str()),
                    &named.value,
                );
            }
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

/// Visit one Python expression.
pub(super) fn visit_expr<'ast>(driver: &mut SemanticDriver<'ast>, expr: &'ast Expr) {
    let key = semantic_types::scoped_span(driver.origin, expr.range());
    driver.record_scope(expr.range());
    driver.semantic.push_node(expr);
    match expr {
        Expr::Name(name) => visit_name_expr(driver, name, expr, key),
        Expr::Attribute(attr) => {
            driver.active_attrs.push(key);
            visit_expr(driver, &attr.value);
            let popped = driver.active_attrs.pop();
            debug_assert!(popped.is_some(), "matching attribute stack frame");
            driver.record_qualified(expr, key);
        }
        Expr::Lambda(lam) => {
            if let Some(params) = &lam.parameters {
                visit_param_defaults_and_annotations(
                    driver,
                    params,
                    DeferredScopePolicy::Standard,
                );
            }
            driver.semantic.push_scope(ScopeKind::Lambda(lam));
            if let Some(params) = &lam.parameters {
                bind_parameters(driver, params);
            }
            driver.deferred_bodies.push(DeferredBody::Lambda {
                body: &lam.body,
                snapshot: driver.semantic.snapshot(),
                origin: driver.origin,
            });
            driver.semantic.pop_scope();
        }
        Expr::ListComp(_)
        | Expr::SetComp(_)
        | Expr::DictComp(_)
        | Expr::Generator(_)
        | Expr::Named(_) => visit_scoped_expr(driver, expr),
        Expr::StringLiteral(lit) => {
            if let AnnotationLookup::Found(idx) =
                annotations::lookup(driver.annotations, driver.origin, SpanKey::from(lit.range()))
                && let Some(entry) = driver.annotations.entries.get(idx.0)
            {
                let scope_policy = if driver.deferred_policy == DeferredScopePolicy::MethodSkipClass
                    || driver.string_ann_policy == DeferredScopePolicy::MethodSkipClass
                {
                    DeferredScopePolicy::MethodSkipClass
                } else {
                    DeferredScopePolicy::Standard
                };
                driver.deferred_exprs.push(DeferredExpr {
                    expr: entry.parsed.expr(),
                    snapshot: driver.semantic.snapshot(),
                    origin: AnnotationOrigin::SubAst(idx),
                    extra_flags: SemanticModelFlags::TYPING_ONLY_ANNOTATION,
                    scope_policy,
                });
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
        | Expr::IpyEscapeCommand(_) => visit_compound_expr(driver, expr),
    }
    driver.semantic.pop_node();
}
