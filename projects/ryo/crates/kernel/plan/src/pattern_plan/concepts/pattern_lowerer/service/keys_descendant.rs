//! Descendant edge key inference and nested inline join promotion.

use super::super::constants::KEY_SLOT_PREFIX;
use super::keys_cache;
use super::keys_summary;
use super::scalar_domain;
use crate::pattern_plan::concepts::lowerer_keys::types::{
    CachedVerdict, DescendantKeyCtx, EdgeTargetId, EnclosingSeal, InlineJoinFound,
    InlineSlotAllocCtx, NestedJoinSearch, NestedJoinWork, PathFanout, PatternTreeSummary,
    PromotedInlineJoin, RootKeyTarget, SeenRef, ShapeId, TargetCacheability, TargetExportState,
};
use crate::pattern_plan::types::{CaptureMode, EdgeKey, MatchElement, Seal, StructuralMatch};
use rustc_hash::FxHashSet;
use ryo_relations::description::types::MultiValuedFields;
use ryo_relations::table::types::Count;
use ryo_ryoql::query_tokens::types::WordText;

/// Search iteratively along `Seal::Exists` edges for a promotable nested inline equality join.
pub(super) fn search_nested_join<'a>(
    summary: &PatternTreeSummary,
    owner_set: &FxHashSet<Count>,
    multi_valued_fields: MultiValuedFields,
    export_state: TargetExportState,
    target_id: ShapeId,
    target: &'a mut StructuralMatch,
) -> NestedJoinSearch<'a> {
    let mut stack: Vec<NestedJoinWork<'a>> = Vec::with_capacity(4_usize);
    let mut visits = Count::ZERO;
    stack.extend(
        target
            .edges
            .iter_mut()
            .enumerate()
            .rev()
            .filter_map(|(edge_idx, child)| {
                if child.seal != Seal::Exists || child.key != EdgeKey::Unkeyed {
                    return None;
                }
                let EdgeTargetId::At(child_id) =
                    keys_summary::edge_target_id(summary, target_id, Count(edge_idx))
                else {
                    return None;
                };
                if keys_summary::summary_has_inline_eq_join(summary, child_id) == SeenRef::No {
                    return None;
                }
                let fanout = keys_summary::path_fanout(child, multi_valued_fields);
                Some(NestedJoinWork {
                    cur_id: child_id,
                    shape: &mut child.target,
                    fanout,
                })
            }),
    );
    while let Some(item) = stack.pop() {
        visits.0 = visits.0.saturating_add(1);
        let local_safe = matches!(
            item.shape.capture,
            CaptureMode::Project | CaptureMode::Operand(_)
        ) || export_state == TargetExportState::ProbeOnly
            || item.fanout == PathFanout::Single;
        if local_safe
            && let InlineJoinFound::Found {
                test_idx,
                owner,
                property,
            } = keys_summary::find_inline_join(item.shape, owner_set)
        {
            return NestedJoinSearch {
                found: PromotedInlineJoin::Found {
                    shape_id: item.cur_id,
                    shape: item.shape,
                    test_idx,
                    owner,
                    property,
                },
                visits,
            };
        }
        stack.extend(item.shape.edges.iter_mut().enumerate().rev().filter_map(
            |(edge_idx, child)| {
                if child.seal != Seal::Exists || child.key != EdgeKey::Unkeyed {
                    return None;
                }
                let EdgeTargetId::At(child_id) =
                    keys_summary::edge_target_id(summary, item.cur_id, Count(edge_idx))
                else {
                    return None;
                };
                if keys_summary::summary_has_inline_eq_join(summary, child_id) == SeenRef::No {
                    return None;
                }
                let next_fanout = if item.fanout == PathFanout::Multiple
                    || keys_summary::path_fanout(child, multi_valued_fields) == PathFanout::Multiple
                {
                    PathFanout::Multiple
                } else {
                    PathFanout::Single
                };
                Some(NestedJoinWork {
                    cur_id: child_id,
                    shape: &mut child.target,
                    fanout: next_fanout,
                })
            },
        ));
    }
    NestedJoinSearch {
        found: PromotedInlineJoin::Absent,
        visits,
    }
}

/// Allocate or reuse a dense capture slot on `ctx.shape`, recording any synthetic slot in `summary`.
pub(super) fn allocate_inline_key_slot(
    ctx: &mut InlineSlotAllocCtx<'_, '_>,
    shape_id: ShapeId,
) -> Count {
    match ctx.shape.capture {
        CaptureMode::Project => Count(0),
        CaptureMode::Operand(index) | CaptureMode::KeyOnly(index) => index,
        CaptureMode::Local => {
            let index = Count::from(ctx.state.names.len());
            let mut label = String::with_capacity(24);
            label.push_str(KEY_SLOT_PREFIX);
            let digits = usize::from(index).to_string();
            label.push_str(&digits);
            ctx.state.names.push(WordText::from(label));
            ctx.shape.capture = CaptureMode::KeyOnly(index);
            keys_summary::record_summary_key_slot(&mut ctx.state.summary, shape_id, index);
            index
        }
    }
}

/// Attempt condition-based key inference on `ctx.edge` and return any cacheability verdict computed.
pub(super) fn attempt_condition_key(
    ctx: &mut DescendantKeyCtx<'_, '_>,
    has_bounded: SeenRef,
    use_restricted: SeenRef,
) -> CachedVerdict {
    let owner_set = if use_restricted == SeenRef::Yes {
        &ctx.state.restricted_owners
    } else {
        &ctx.state.owner_set
    };
    let inferred = scalar_domain::infer_edge_key(ctx.edge, ctx.state.conditions, owner_set);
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
    let NestedJoinSearch { found, visits } = search_nested_join(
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
    let sibling = allocate_inline_key_slot(&mut alloc, shape_id);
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
        let sibling = allocate_inline_key_slot(&mut alloc, target_id);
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
        cached_verdict = attempt_condition_key(ctx, has_bounded, use_restricted);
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
