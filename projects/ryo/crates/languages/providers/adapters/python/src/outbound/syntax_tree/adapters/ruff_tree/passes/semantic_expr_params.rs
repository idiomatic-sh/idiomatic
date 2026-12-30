//! Parameter, type-parameter, lambda, name-load, and stringized-annotation helpers for `semantic_expr`.

use super::super::constants::DUNDER_CLASS;
use super::super::types::{AnnotationLookup, AnnotationOrigin, IdentSlice, ScopedSpan, SpanKey};
use super::annotations;
use super::semantic_arena::OptIdent;
use super::semantic_driver::{SemanticDriver, TrackedLoad};
use super::semantic_expr_queue::{
    DeferredBody, DeferredExpr, DeferredScopePolicy, ExprWork, FunctionRead,
};
use super::semantic_qual;
use super::semantic_types::{
    ArenaBindingKind, ArenaHandleError, ArenaScopeKind, OccIdx, OccResolution, OccSite, OptBinding,
    QualPrefix, RecordedOcc, SemanticTarget,
};
use ruff_python_ast::{
    ExprLambda, ExprName, ExprStringLiteral, NodeKind as RuffNodeKind, Parameters, TypeParam,
    TypeParams,
};
use ruff_python_semantic::{BindingFlags, ScopeId, SemanticModelFlags};
use ruff_text_size::{Ranged as _, TextRange, TextSize};
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;

/// Queue parameter defaults and annotations onto `stack` in exact forward evaluation order.
pub(super) fn push_param_defaults_and_annotations<'ast>(
    params: &'ast Parameters,
    policy: DeferredScopePolicy,
    header_scope: ScopeId,
    enclosing_scope: ScopeId,
    stack: &mut Vec<ExprWork<'ast>>,
) {
    let base = stack.len();
    let in_type_header = header_scope != enclosing_scope;
    for param in params
        .posonlyargs
        .iter()
        .chain(&params.args)
        .chain(&params.kwonlyargs)
    {
        if let Some(default) = &param.default {
            if in_type_header {
                stack.push(ExprWork::RecordRegion(default.range(), header_scope));
            }
            stack.push(ExprWork::Expr(default));
        }
        if let Some(ann) = &param.parameter.annotation {
            stack.push(ExprWork::Annotation(ann, policy));
        }
    }
    if let Some(vararg) = &params.vararg
        && let Some(ann) = &vararg.annotation
    {
        stack.push(ExprWork::Annotation(ann, policy));
    }
    if let Some(kwarg) = &params.kwarg
        && let Some(ann) = &kwarg.annotation
    {
        stack.push(ExprWork::Annotation(ann, policy));
    }
    if let Some(added) = stack.get_mut(base..) {
        added.reverse();
    }
}

/// Whether `scope_id` lies inside a class scope without an intervening `DunderClassCell`.
pub(super) fn needs_dunder_class_cell(
    driver: &SemanticDriver<'_, '_>,
    scope_id: ScopeId,
) -> Result<Flag, ArenaHandleError> {
    for sid in driver.arena.ancestor_ids(scope_id) {
        match driver.arena.scope_kind(sid)? {
            ArenaScopeKind::DunderClassCell => return Ok(Flag::Lowered),
            ArenaScopeKind::Class => return Ok(Flag::Raised),
            ArenaScopeKind::Module
            | ArenaScopeKind::Function
            | ArenaScopeKind::Generator
            | ArenaScopeKind::Type
            | ArenaScopeKind::Lambda => {}
        }
    }
    Ok(Flag::Lowered)
}

/// Push the implicit `DunderClassCell` closure scope and bind `__class__` inside it.
pub(super) fn push_dunder_class_cell(
    driver: &mut SemanticDriver<'_, '_>,
    range: TextRange,
) -> Result<(), ArenaHandleError> {
    let cell_scope = driver.arena.push_scope(ArenaScopeKind::DunderClassCell)?;
    let cell_bid = driver.arena.push_binding(
        range,
        ArenaBindingKind::DunderClassCell,
        BindingFlags::empty(),
        QualPrefix::NONE,
        OptIdent::None,
        OptIdent::None,
    )?;
    driver.add_to_scope(cell_scope, IdentSlice(DUNDER_CLASS), cell_bid)
}

/// Bind parameters of a `lambda` inside its new scope and queue its deferred body.
pub(super) fn finish_lambda<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    lam: &'ast ExprLambda,
    enclosing_scope: ScopeId,
) -> Result<(), ArenaHandleError> {
    let needs_cell = needs_dunder_class_cell(driver, enclosing_scope)?;
    if needs_cell == Flag::Raised {
        push_dunder_class_cell(driver, lam.range())?;
    }
    let lam_scope = driver.arena.push_scope(ArenaScopeKind::Lambda)?;
    if let Some(params) = &lam.parameters {
        bind_parameters(driver, params, enclosing_scope)?;
    }
    driver.record_scope_region(lam.body.range(), lam_scope)?;
    driver.deferred_bodies.push(DeferredBody::Lambda {
        body: &lam.body,
        snapshot: driver.arena.snapshot(),
        origin: driver.origin,
    });
    driver.arena.pop_scope()?;
    if needs_cell == Flag::Raised {
        driver.arena.pop_scope()?;
    }
    Ok(())
}

/// Record a read of `ExprName` and any pending function-scope hoist record.
pub(super) fn visit_name_expr<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    name: &'ast ExprName,
    key: ScopedSpan,
) -> Result<(), ArenaHandleError> {
    let ident = IdentSlice(name.id.as_str());
    let TrackedLoad {
        resolution: mut res,
        is_local: resolved_in_cur_scope,
    } = driver.resolve_name_load_tracked(name)?;
    let check_del_builtin = match res {
        OccResolution::Unbound => Flag::Raised,
        OccResolution::Binding(bid) => {
            if matches!(driver.arena.binding(bid)?.kind, ArenaBindingKind::Deletion) {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        OccResolution::Builtin
        | OccResolution::ExternalGlobal
        | OccResolution::DeletedGlobalBuiltin(_)
        | OccResolution::UnboundDeletedBuiltin => Flag::Lowered,
    };
    if check_del_builtin == Flag::Raised
        && driver.is_builtin(ident) == Flag::Raised
        && driver.is_deleted_global_builtin(ident)? == Flag::Raised
    {
        semantic_qual::bloom_insert(&mut driver.qual_head_bloom, ident);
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
        OccResolution::Binding(bid) => driver.is_qual_eligible(driver.arena.scope_id, bid)?,
        OccResolution::Builtin
        | OccResolution::DeletedGlobalBuiltin(_)
        | OccResolution::UnboundDeletedBuiltin => Flag::Raised,
        OccResolution::ExternalGlobal | OccResolution::Unbound => Flag::Lowered,
    };
    let occ_idx = OccIdx(driver.occurrences.len());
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
    if resolved_in_cur_scope == Flag::Lowered
        && let Some(reads) = driver.function_reads.last_mut()
        && matches!(
            driver.arena.scope_get(driver.arena.scope_id, ident)?,
            OptBinding::None
        )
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
            occ_start: key.span.start,
            name: ident,
            prev_outer,
        });
    }
    Ok(())
}

/// Queue any parsed PEP 484 stringized annotation attached to `lit`.
pub(super) fn handle_string_literal<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    lit: &'ast ExprStringLiteral,
) -> Result<(), ArenaHandleError> {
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
        let sub_origin = AnnotationOrigin::SubAst(idx);
        let active_scope = driver.arena.scope_id;
        driver.record_origin_scope_region(
            sub_origin,
            TextRange::new(TextSize::new(0), TextSize::new(u32::MAX)),
            active_scope,
        )?;
        driver.deferred_exprs.push(DeferredExpr {
            expr: entry.parsed.expr(),
            snapshot: driver.arena.snapshot(),
            origin: sub_origin,
            extra_flags: SemanticModelFlags::TYPING_ONLY_ANNOTATION,
            scope_policy,
        });
    }
    Ok(())
}

/// Bind PEP 695 type parameters in the current `ArenaScopeKind::Type` and defer bounds/defaults.
pub(super) fn bind_type_params<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    params: &'ast TypeParams,
) -> Result<(), ArenaHandleError> {
    let scope = driver.arena.scope_id;
    for tp in &params.type_params {
        match tp {
            TypeParam::TypeVar(tv) => {
                driver.bind_in_scope(
                    scope,
                    IdentSlice(tv.name.as_str()),
                    tv.name.range(),
                    ArenaBindingKind::TypeParam,
                    BindingFlags::empty(),
                    OccSite {
                        range: tv.range(),
                        kind: RuffNodeKind::TypeParamTypeVar,
                    },
                )?;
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
                    ArenaBindingKind::TypeParam,
                    BindingFlags::empty(),
                    OccSite {
                        range: ps.range(),
                        kind: RuffNodeKind::TypeParamParamSpec,
                    },
                )?;
                if let Some(default) = &ps.default {
                    driver.defer_type_param_expr(default);
                }
            }
            TypeParam::TypeVarTuple(tvt) => {
                driver.bind_in_scope(
                    scope,
                    IdentSlice(tvt.name.as_str()),
                    tvt.name.range(),
                    ArenaBindingKind::TypeParam,
                    BindingFlags::empty(),
                    OccSite {
                        range: tvt.range(),
                        kind: RuffNodeKind::TypeParamTypeVarTuple,
                    },
                )?;
                if let Some(default) = &tvt.default {
                    driver.defer_type_param_expr(default);
                }
            }
        }
    }
    Ok(())
}

/// Bind all parameters of a `def` or `lambda` into the active function/lambda scope,
/// recording `Parameter` regions (and restoring enclosing/type scope for nested annotations).
pub(super) fn bind_parameters<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    params: &'ast Parameters,
    header_scope: ScopeId,
) -> Result<(), ArenaHandleError> {
    let scope = driver.arena.scope_id;
    for param in params
        .posonlyargs
        .iter()
        .chain(&params.args)
        .chain(&params.kwonlyargs)
    {
        driver.record_scope_region(param.parameter.range(), scope)?;
        if let Some(ann) = &param.parameter.annotation {
            driver.record_scope_region(ann.range(), header_scope)?;
        }
        driver.bind_in_scope(
            scope,
            IdentSlice(param.parameter.name.as_str()),
            param.parameter.name.range(),
            ArenaBindingKind::Argument,
            BindingFlags::empty(),
            OccSite {
                range: param.parameter.range(),
                kind: RuffNodeKind::Parameter,
            },
        )?;
    }
    if let Some(vararg) = &params.vararg {
        driver.record_scope_region(vararg.range(), scope)?;
        if let Some(ann) = &vararg.annotation {
            driver.record_scope_region(ann.range(), header_scope)?;
        }
        driver.bind_in_scope(
            scope,
            IdentSlice(vararg.name.as_str()),
            vararg.name.range(),
            ArenaBindingKind::Argument,
            BindingFlags::empty(),
            OccSite {
                range: vararg.range(),
                kind: RuffNodeKind::Parameter,
            },
        )?;
    }
    if let Some(kwarg) = &params.kwarg {
        driver.record_scope_region(kwarg.range(), scope)?;
        if let Some(ann) = &kwarg.annotation {
            driver.record_scope_region(ann.range(), header_scope)?;
        }
        driver.bind_in_scope(
            scope,
            IdentSlice(kwarg.name.as_str()),
            kwarg.name.range(),
            ArenaBindingKind::Argument,
            BindingFlags::empty(),
            OccSite {
                range: kwarg.range(),
                kind: RuffNodeKind::Parameter,
            },
        )?;
    }
    Ok(())
}
