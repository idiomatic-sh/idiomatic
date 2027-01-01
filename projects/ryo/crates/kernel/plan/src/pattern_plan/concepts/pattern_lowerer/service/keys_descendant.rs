//! Descendant edge key inference and nested inline join promotion.

use super::keys_cache;
use super::keys_match;
use super::keys_summary;
use crate::pattern_plan::concepts::lowerer_keys::types::{
    CachedVerdict, DescendantKeyCtx, EnclosingSeal, InlineJoinFound, InlineSlotAllocCtx,
    KeyLookupRef, NestedJoinSearch, PromotedInlineJoin, RootKeyTarget, SeenRef, ShapeId,
    TargetCacheability, TargetExportState,
};
use crate::pattern_plan::types::{EdgeKey, MatchElement, Seal};

/// Attempt condition-based key inference on `ctx.edge` and return any cacheability verdict computed.
pub(super) fn attempt_condition_key(
    ctx: &mut DescendantKeyCtx<'_, '_>,
    target_id: ShapeId,
    has_bounded: SeenRef,
    use_restricted: SeenRef,
) -> CachedVerdict {
    let owner_set = if use_restricted == SeenRef::Yes {
        &ctx.state.restricted_owners
    } else {
        &ctx.state.owner_set
    };
    let inferred = keys_match::infer_edge_key(
        ctx.edge,
        target_id,
        KeyLookupRef {
            summary: &ctx.state.summary,
            cond_index: &ctx.state.cond_index,
        },
        owner_set,
    );
    let EdgeKey::Equal { sibling, .. } = inferred else {
        return CachedVerdict::Unevaluated;
    };
    if keys_summary::root_key_target(&ctx.edge.target, sibling) == RootKeyTarget::Root
        || has_bounded == SeenRef::No
    {
        ctx.edge.key = inferred;
        return CachedVerdict::Evaluated(TargetCacheability::Cacheable);
    }
    let summary = keys_cache::analyze_nested_desc_cacheability(
        &ctx.edge.target,
        owner_set,
        ctx.state.conditions,
    );
    ctx.state.shape_visits.0 = ctx.state.shape_visits.0.saturating_add(summary.visits.0);
    if summary.bounded_ok == TargetCacheability::Cacheable
        && !summary.cardinality_slots.contains(&sibling)
    {
        ctx.edge.key = inferred;
    }
    CachedVerdict::Evaluated(summary.bounded_ok)
}

/// Promote an eligible nested inline join onto `ctx.edge` after validating cacheability.
pub(super) fn promote_nested_join(
    ctx: &mut DescendantKeyCtx<'_, '_>,
    target_id: ShapeId,
    has_bounded: SeenRef,
    cached_verdict: CachedVerdict,
    use_restricted: SeenRef,
) {
    let export_state =
        if keys_summary::summary_has_user_bound(&ctx.state.summary, target_id) == SeenRef::No {
            TargetExportState::ProbeOnly
        } else {
            TargetExportState::Exporting
        };
    if has_bounded == SeenRef::Yes && cached_verdict == CachedVerdict::Unevaluated {
        let owners = if use_restricted == SeenRef::Yes {
            &ctx.state.restricted_owners
        } else {
            &ctx.state.owner_set
        };
        let summary = keys_cache::analyze_nested_desc_cacheability(
            &ctx.edge.target,
            owners,
            ctx.state.conditions,
        );
        ctx.state.shape_visits.0 = ctx.state.shape_visits.0.saturating_add(summary.visits.0);
        if summary.bounded_ok == TargetCacheability::Uncacheable {
            return;
        }
    }
    let owners = if use_restricted == SeenRef::Yes {
        &ctx.state.restricted_owners
    } else {
        &ctx.state.owner_set
    };
    let NestedJoinSearch { found, visits } = keys_match::search_nested_join(
        &ctx.state.summary,
        owners,
        ctx.state.multi_valued_fields,
        export_state,
        target_id,
        &mut ctx.edge.target,
    );
    ctx.state.shape_visits.0 = ctx.state.shape_visits.0.saturating_add(visits.0);
    let PromotedInlineJoin::Found {
        shape_id,
        shape: cur,
        test_idx,
        owner,
        property,
    } = found
    else {
        return;
    };
    let mut alloc = InlineSlotAllocCtx {
        state: ctx.state,
        shape: cur,
    };
    let sibling = keys_match::allocate_inline_key_slot(&mut alloc, shape_id);
    drop(alloc.shape.tests.remove(test_idx.0));
    ctx.edge.key = EdgeKey::Equal {
        sibling,
        owner,
        property,
    };
}

/// Infer an acyclic `EdgeKey::Equal` on a candidate node-only `Navigation::Descendant` edge.
pub(super) fn infer_descendant_key(
    ctx: &mut DescendantKeyCtx<'_, '_>,
    target_id: ShapeId,
    enclosing: EnclosingSeal,
    use_restricted: SeenRef,
) {
    let active_empty = if use_restricted == SeenRef::Yes {
        ctx.state.restricted_owners.is_empty()
    } else {
        ctx.state.owner_set.is_empty()
    };
    if ctx.edge.target.element != MatchElement::Node || active_empty {
        return;
    }
    let root_join = {
        let owners = if use_restricted == SeenRef::Yes {
            &ctx.state.restricted_owners
        } else {
            &ctx.state.owner_set
        };
        keys_summary::find_inline_join(&ctx.edge.target, owners)
    };
    if let InlineJoinFound::Found {
        owner, property, ..
    } = root_join
    {
        let mut alloc = InlineSlotAllocCtx {
            state: ctx.state,
            shape: &mut ctx.edge.target,
        };
        let sibling = keys_match::allocate_inline_key_slot(&mut alloc, target_id);
        ctx.edge.key = EdgeKey::Equal {
            sibling,
            owner,
            property,
        };
        return;
    }
    let has_bounded = keys_summary::summary_has_bounded_quantifier(&ctx.state.summary, target_id);
    let mut cached_verdict = CachedVerdict::Unevaluated;
    if enclosing == EnclosingSeal::ExistsOnly
        && ctx.edge.seal == Seal::Exists
        && !ctx.state.conditions.is_empty()
        && keys_summary::summary_has_user_bound(&ctx.state.summary, target_id) == SeenRef::Yes
    {
        cached_verdict = attempt_condition_key(ctx, target_id, has_bounded, use_restricted);
        if ctx.edge.key != EdgeKey::Unkeyed {
            return;
        }
    }
    if cached_verdict == CachedVerdict::Evaluated(TargetCacheability::Uncacheable)
        || keys_summary::summary_has_inline_eq_join(&ctx.state.summary, target_id) == SeenRef::No
    {
        return;
    }
    promote_nested_join(ctx, target_id, has_bounded, cached_verdict, use_restricted);
}
