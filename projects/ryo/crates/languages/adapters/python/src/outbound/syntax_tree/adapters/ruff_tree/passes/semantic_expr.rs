//! Expression, comprehension, and parameter traversal helpers for `SemanticDriver`.

use super::super::types::{AnnotationLookup, AnnotationOrigin, IdentSlice, ScopedSpan, SpanKey};
use super::annotations;
use super::semantic_driver::SemanticDriver;
use super::semantic_types::{
    self, DeferredBody, DeferredExpr, DeferredScopePolicy, FunctionRead, OccResolution, OccSite,
    OptBinding, RecordedOcc, SemanticTarget,
};
use ruff_python_ast::{
    Arguments, Comprehension, Expr, ExprName, FStringPartRef, InterpolatedStringElement,
    NodeKind as RuffNodeKind, Parameters, TypeParam, TypeParams,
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

/// Copyable subset of `BindingKind` used by assignment, loop, with-item, and annotation targets.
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
    /// Convert into the corresponding `ruff_python_semantic::BindingKind`.
    const fn into_binding_kind<'ast>(self) -> BindingKind<'ast> {
        match self {
            Self::Assignment => BindingKind::Assignment,
            Self::LoopVar => BindingKind::LoopVar,
            Self::WithItemVar => BindingKind::WithItemVar,
            Self::Annotation => BindingKind::Annotation,
        }
    }
}

/// Iteratively visit an assignment/loop/with target expression.
pub(super) fn visit_target<'ast>(
    driver: &mut SemanticDriver<'ast>,
    root: &'ast Expr,
    kind: TargetBindingKind,
) {
    let mut stack = vec![root];
    while let Some(target) = stack.pop() {
        driver.record_scope(target.range());
        match target {
            Expr::Name(name) => {
                let scope = driver.semantic.scope_id;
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
                );
            }
            Expr::Attribute(attr) => visit_expr(driver, &attr.value),
            Expr::Subscript(sub) => {
                visit_expr(driver, &sub.value);
                visit_expr(driver, &sub.slice);
            }
            Expr::Tuple(tup) => stack.extend(tup.elts.iter().rev()),
            Expr::List(list) => stack.extend(list.elts.iter().rev()),
            Expr::Starred(starred) => stack.push(&starred.value),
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
                    OccSite {
                        range: tv.range(),
                        kind: RuffNodeKind::TypeParamTypeVar,
                    },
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
                    OccSite {
                        range: ps.range(),
                        kind: RuffNodeKind::TypeParamParamSpec,
                    },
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
                    OccSite {
                        range: tvt.range(),
                        kind: RuffNodeKind::TypeParamTypeVarTuple,
                    },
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
            OccSite {
                range: param.parameter.range(),
                kind: RuffNodeKind::Parameter,
            },
        );
    }
    if let Some(vararg) = &params.vararg {
        driver.bind_in_scope(
            scope,
            IdentSlice(vararg.name.as_str()),
            vararg.name.range(),
            BindingKind::Argument,
            BindingFlags::empty(),
            OccSite {
                range: vararg.range(),
                kind: RuffNodeKind::Parameter,
            },
        );
    }
    if let Some(kwarg) = &params.kwarg {
        driver.bind_in_scope(
            scope,
            IdentSlice(kwarg.name.as_str()),
            kwarg.name.range(),
            BindingKind::Argument,
            BindingFlags::empty(),
            OccSite {
                range: kwarg.range(),
                kind: RuffNodeKind::Parameter,
            },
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

/// Visit one trailing comprehension clause's iter, target, and `if` filters.
fn visit_comp_clause<'ast>(driver: &mut SemanticDriver<'ast>, comp: &'ast Comprehension) {
    visit_expr(driver, &comp.iter);
    visit_target(driver, &comp.target, TargetBindingKind::LoopVar);
    for cond in &comp.ifs {
        visit_expr(driver, cond);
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
        visit_target(driver, &first.target, TargetBindingKind::LoopVar);
        for cond in &first.ifs {
            visit_expr(driver, cond);
        }
        for comp in rest {
            visit_comp_clause(driver, comp);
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

/// Iteratively visit interpolated f-string / t-string elements.
fn visit_interpolated<'ast>(
    driver: &mut SemanticDriver<'ast>,
    elements: &'ast [InterpolatedStringElement],
) {
    let mut stack: Vec<&'ast InterpolatedStringElement> = Vec::with_capacity(elements.len());
    stack.extend(elements.iter().rev());
    while let Some(elt) = stack.pop() {
        if let InterpolatedStringElement::Interpolation(interp) = elt {
            visit_expr(driver, &interp.expression);
            if let Some(spec) = &interp.format_spec {
                stack.extend(spec.elements.iter().rev());
            }
        }
    }
}

/// Record a read of `ExprName` and any pending function-scope hoist record.
fn visit_name_expr<'ast>(driver: &mut SemanticDriver<'ast>, name: &'ast ExprName, key: ScopedSpan) {
    let mut res = driver.resolve_name_load(name);
    let check_del_builtin = match res {
        OccResolution::Unbound => true,
        OccResolution::Binding(bid) => {
            matches!(driver.semantic.binding(bid).kind, BindingKind::Deletion)
        }
        OccResolution::Builtin
        | OccResolution::ExternalGlobal
        | OccResolution::DeletedGlobalBuiltin(_)
        | OccResolution::UnboundDeletedBuiltin => false,
    };
    if check_del_builtin
        && driver.is_builtin(IdentSlice(name.id.as_str())) == Flag::Raised
        && driver.is_deleted_global_builtin(IdentSlice(name.id.as_str())) == Flag::Raised
    {
        super::semantic_qual::bloom_insert(&mut driver.qual_head_bloom, name.id.as_str());
        res = match res {
            OccResolution::Binding(bid) => OccResolution::DeletedGlobalBuiltin(bid),
            OccResolution::Builtin
            | OccResolution::ExternalGlobal
            | OccResolution::Unbound
            | OccResolution::DeletedGlobalBuiltin(_)
            | OccResolution::UnboundDeletedBuiltin => OccResolution::UnboundDeletedBuiltin,
        };
    }
    let qual_eligible = match res {
        OccResolution::Binding(bid) => driver.is_qual_eligible(driver.semantic.scope_id, bid),
        OccResolution::Builtin
        | OccResolution::DeletedGlobalBuiltin(_)
        | OccResolution::UnboundDeletedBuiltin => Flag::Raised,
        OccResolution::ExternalGlobal | OccResolution::Unbound => Flag::Lowered,
    };
    let occ_idx = driver.occurrences.len();
    driver.put_occ(
        SemanticTarget {
            span: key,
            kind: RuffNodeKind::ExprName,
        },
        RecordedOcc {
            resolution: res,
            access: BindingAccess::Read,
            use_site_reads: Flag::Lowered,
            qual_eligible,
        },
    );
    if let Some(reads) = driver.function_reads.last_mut()
        && driver
            .semantic
            .current_scope()
            .get(name.id.as_str())
            .is_none()
    {
        let prev_outer = match res {
            OccResolution::Binding(bid) | OccResolution::DeletedGlobalBuiltin(bid) => {
                OptBinding::Some(bid)
            }
            OccResolution::Builtin
            | OccResolution::ExternalGlobal
            | OccResolution::Unbound
            | OccResolution::UnboundDeletedBuiltin => OptBinding::None,
        };
        reads.push(FunctionRead {
            occ_idx,
            occ_start: u32::from(key.span.start),
            name: IdentSlice(name.id.as_str()),
            prev_outer,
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
        Expr::Attribute(attr) => visit_expr(driver, &attr.value),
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
                    OccSite {
                        range: name.range(),
                        kind: RuffNodeKind::ExprName,
                    },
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
        Expr::Name(name) => visit_name_expr(driver, name, key),
        Expr::Lambda(lam) => {
            if let Some(params) = &lam.parameters {
                visit_param_defaults_and_annotations(driver, params, DeferredScopePolicy::Standard);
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
            if let AnnotationLookup::Found(idx) = annotations::lookup(
                driver.annotations,
                driver.origin,
                SpanKey::from(lit.range()),
            ) && let Some(entry) = driver.annotations.entries.get(idx.0)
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
