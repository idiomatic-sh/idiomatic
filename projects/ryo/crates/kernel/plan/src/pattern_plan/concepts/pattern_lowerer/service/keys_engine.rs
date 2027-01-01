//! Iterative stack-machine state transitions for acyclic `EdgeKey::Equal` inference.

use super::keys_descendant;
use super::keys_match;
use super::keys_summary;
use crate::pattern_plan::concepts::lowerer_keys::types::{
    BoundedFrameIdx, DeferredSiblingEdge, DescendantKeyCtx, DirectEdgeCtx, EdgeTargetId,
    EnclosingSeal, FramePhase, InlineOwnerScope, KeyFrame, KeyInferEngine, KeyInferState,
    KeyLookupRef, KeyedNestedScope, KeyedNestedSibling, PendingPost, PushFrameCtx, RootKeyTarget,
    SealBinding, SeenRef, ShapeId, ShapeSlot, SiblingSlotNode, SlabLink, SlotPresence,
};
use crate::pattern_plan::types::{CaptureMode, EdgeKey, Navigation, Seal, StructuralEdge};
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_relations::description::types::FieldMultiplicity;
use ryo_relations::table::types::Count;
use std::collections::BTreeSet;

/// Determine whether an edge carries a `KeyedNested` sibling slot into its child frame.
fn keyed_nested_sibling(edge: &StructuralEdge) -> KeyedNestedSibling {
    match edge.key {
        EdgeKey::Equal { sibling, .. }
            if keys_summary::root_key_target(&edge.target, sibling) == RootKeyTarget::Nested =>
        {
            KeyedNestedSibling::Slot(sibling)
        }
        EdgeKey::Unkeyed | EdgeKey::Equal { .. } => KeyedNestedSibling::Absent,
    }
}

/// Record a capture slot into `owner_set`, `undo_slots`, and `owner_slot_pos`.
pub(super) fn insert_owner_slot(state: &mut KeyInferState<'_>, slot: Count) {
    if state.owner_set.insert(slot) {
        let pos = Count(state.undo_slots.len());
        state.undo_slots.push(slot);
        state.owner_slot_pos.extend([(slot, pos)]);
    }
}

/// Enter a non-leaf `StructuralMatch` and push its frame onto `ctx.engine.stack`.
pub(super) fn push_shape_frame(
    ctx: PushFrameCtx<'_, '_, '_>,
    shape_id: ShapeId,
    enclosing: EnclosingSeal,
    entry_seal: Seal,
    keyed_nested_sibling: KeyedNestedSibling,
) {
    let engine = ctx.engine;
    let shape = ctx.shape;
    engine.state.shape_visits.0 = engine.state.shape_visits.0.saturating_add(1);
    let watermark = Count(engine.state.undo_slots.len());
    let keyed_nested = match keyed_nested_sibling {
        KeyedNestedSibling::Slot(sibling) => KeyedNestedScope::Active {
            sibling,
            outer_watermark: watermark,
        },
        KeyedNestedSibling::Absent => KeyedNestedScope::None,
    };
    let (prev_top, prev_strict_bounded, prev_nearest_bounded) = match engine.stack.last() {
        Some(parent) => (
            parent.top_keyed_watermark,
            parent.strict_bounded_keyed_watermark,
            parent.nearest_bounded_idx,
        ),
        None => (Count::ZERO, Count::ZERO, BoundedFrameIdx::None),
    };
    let my_idx = Count(engine.stack.len());
    let top_keyed_watermark = match keyed_nested {
        KeyedNestedScope::Active {
            outer_watermark, ..
        } => Count(prev_top.0.max(outer_watermark.0)),
        KeyedNestedScope::None => prev_top,
    };
    let strict_bounded_keyed_watermark = if entry_seal == Seal::Exists {
        prev_strict_bounded
    } else {
        prev_top
    };
    let nearest_bounded_idx = if entry_seal == Seal::Exists {
        prev_nearest_bounded
    } else {
        BoundedFrameIdx::At(my_idx)
    };
    match shape.capture {
        CaptureMode::Project => insert_owner_slot(&mut engine.state, Count(0)),
        CaptureMode::Operand(index) | CaptureMode::KeyOnly(index) => {
            insert_owner_slot(&mut engine.state, index);
        }
        CaptureMode::Local => {}
    }
    let mut collected_bound = Vec::new();
    if let ShapeSlot::Slot(slot) =
        keys_summary::summary_direct_user_slot(&engine.state.summary, shape_id)
    {
        collected_bound.push(slot);
    }
    if matches!(keyed_nested, KeyedNestedScope::Active { .. }) {
        engine.active_keyed_frames.push(my_idx);
    }
    engine.stack.push(KeyFrame {
        shape_id,
        edge_cursor: Count::ZERO,
        enclosing,
        keyed_nested,
        top_keyed_watermark,
        strict_bounded_keyed_watermark,
        nearest_bounded_idx,
        watermark,
        phase: FramePhase::Direct,
        remaining: shape.edges.iter_mut(),
        deferred: Vec::new(),
        sibling_field_heads: FxHashMap::with_hasher(FxBuildHasher),
        sibling_field_nodes: Vec::new(),
        multi_field_slots: FxHashSet::with_hasher(FxBuildHasher),
        skipped_slots: BTreeSet::new(),
        collected_bound,
        pending_post: PendingPost::None,
    });
}

/// Compute the minimum `undo_slots` watermark permitted for an edge's `owner` slot.
pub(super) fn min_allowed_watermark(
    engine: &mut KeyInferEngine<'_, '_>,
    target_id: ShapeId,
    edge: &StructuralEdge,
) -> Count {
    engine.state.frame_inspections.0 = engine.state.frame_inspections.0.saturating_add(1);
    if engine.active_keyed_frames.is_empty() {
        return Count::ZERO;
    }
    let Some(top) = engine.stack.last() else {
        return Count::ZERO;
    };
    if edge.seal != Seal::Exists {
        return top.top_keyed_watermark;
    }
    let mut min_watermark = top.strict_bounded_keyed_watermark;
    let stop_below = match top.nearest_bounded_idx {
        BoundedFrameIdx::None => 0_usize,
        BoundedFrameIdx::At(idx) => idx.0,
    };
    for &frame_idx in engine.active_keyed_frames.iter().rev() {
        if frame_idx.0 < stop_below {
            break;
        }
        engine.state.frame_inspections.0 = engine.state.frame_inspections.0.saturating_add(1);
        let Some(frame) = engine.stack.get(frame_idx.0) else {
            break;
        };
        if let KeyedNestedScope::Active {
            sibling,
            outer_watermark,
        } = frame.keyed_nested
        {
            if outer_watermark.0 <= min_watermark.0 {
                break;
            }
            if keys_summary::summary_slot_presence(&engine.state.summary, target_id, sibling)
                == SlotPresence::Bound
            {
                min_watermark = outer_watermark;
                break;
            }
        }
    }
    min_watermark
}

/// Populate `engine.state.restricted_owners` with inner slots at or after `min_watermark`.
pub(super) fn fill_restricted_owners(engine: &mut KeyInferEngine<'_, '_>, min_watermark: Count) {
    engine.state.restricted_owners.clear();
    engine.state.restricted_owners.shrink_to(64_usize);
    if let Some(tail) = engine.state.undo_slots.get(min_watermark.0..) {
        engine.state.restricted_owners.extend(tail.iter().copied());
    }
    for &frame_idx in &engine.active_keyed_frames {
        engine.state.frame_inspections.0 = engine.state.frame_inspections.0.saturating_add(1);
        if let Some(frame) = engine.stack.get(frame_idx.0)
            && let KeyedNestedScope::Active {
                outer_watermark, ..
            } = frame.keyed_nested
            && outer_watermark.0 <= min_watermark.0
        {
            keys_summary::remove_skipped_slots(
                &mut engine.state.restricted_owners,
                &frame.skipped_slots,
            );
        }
    }
}

/// Apply pending post-child slot recording for a completed binding edge on the top frame.
pub(super) fn apply_pending_post(engine: &mut KeyInferEngine<'_, '_>) {
    let pending = {
        let Some(top) = engine.stack.last_mut() else {
            return;
        };
        std::mem::replace(&mut top.pending_post, PendingPost::None)
    };
    let PendingPost::Record {
        navigation,
        seal,
        multiplicity,
        from_direct,
        key_owner,
        bound,
    } = pending
    else {
        return;
    };
    if let ShapeSlot::Slot(owner) = key_owner
        && !bound.is_empty()
        && !engine.active_keyed_frames.is_empty()
    {
        let owner_pos = engine.state.owner_slot_pos.get(&owner).copied();
        for &frame_idx in &engine.active_keyed_frames {
            engine.state.frame_inspections.0 = engine.state.frame_inspections.0.saturating_add(1);
            if let Some(frame) = engine.stack.get_mut(frame_idx.0)
                && let KeyedNestedScope::Active {
                    outer_watermark, ..
                } = frame.keyed_nested
            {
                let is_outer = owner_pos.is_some_and(|pos| pos.0 < outer_watermark.0);
                if is_outer || frame.skipped_slots.contains(&owner) {
                    frame.skipped_slots.extend(bound.iter().copied());
                }
            }
        }
    }
    let Some(frame) = engine.stack.last_mut() else {
        return;
    };
    frame.collected_bound.extend_from_slice(&bound);
    if from_direct == SeenRef::Yes {
        if matches!(navigation, Navigation::Field(_) | Navigation::Child) && seal == Seal::Exists {
            let mut head = match frame.sibling_field_heads.get(&navigation) {
                Some(&existing) => existing,
                None => SlabLink::Empty,
            };
            for &slot in &bound {
                let node_idx = Count(frame.sibling_field_nodes.len());
                frame
                    .sibling_field_nodes
                    .push(SiblingSlotNode { slot, next: head });
                head = SlabLink::Node(node_idx);
            }
            if head != SlabLink::Empty {
                frame.sibling_field_heads.extend([(navigation, head)]);
            }
            if multiplicity == FieldMultiplicity::Multiple {
                frame.multi_field_slots.extend(bound.iter().copied());
            }
        }
        for slot in bound {
            insert_owner_slot(&mut engine.state, slot);
        }
    }
}

/// Infer an equality key on one non-sibling (`Direct`-phase) edge.
pub(super) fn infer_direct_edge_key(
    ctx: &mut DirectEdgeCtx<'_, '_, '_>,
    target_id: ShapeId,
    multiplicity: FieldMultiplicity,
    use_restricted: SeenRef,
) {
    let engine = &mut *ctx.engine;
    let edge = &mut *ctx.edge;
    if edge.key != EdgeKey::Unkeyed {
        return;
    }
    let Some(top) = engine.stack.last() else {
        return;
    };
    let frame_enclosing = top.enclosing;
    if edge.navigation == Navigation::Descendant {
        let mut desc_ctx = DescendantKeyCtx {
            state: &mut engine.state,
            edge,
        };
        keys_descendant::infer_descendant_key(
            &mut desc_ctx,
            target_id,
            frame_enclosing,
            use_restricted,
        );
    } else if matches!(edge.navigation, Navigation::Field(_) | Navigation::Child) {
        if let Some(&head) = top.sibling_field_heads.get(&edge.navigation) {
            engine.state.sibling_scratch.clear();
            engine.state.sibling_scratch.shrink_to(64_usize);
            let mut cur = head;
            while let SlabLink::Node(idx) = cur {
                let Some(&node) = top.sibling_field_nodes.get(idx.0) else {
                    break;
                };
                engine.state.sibling_scratch.extend([node.slot]);
                cur = node.next;
            }
            let mut inline_ctx = DescendantKeyCtx {
                state: &mut engine.state,
                edge,
            };
            keys_match::infer_inline_join_edge_key(
                &mut inline_ctx,
                target_id,
                InlineOwnerScope::SiblingScratch,
            );
            if edge.key == EdgeKey::Unkeyed
                && frame_enclosing == EnclosingSeal::ExistsOnly
                && !engine.state.conditions.is_empty()
                && keys_summary::summary_has_user_bound(&engine.state.summary, target_id)
                    == SeenRef::Yes
            {
                edge.key = keys_match::infer_edge_key(
                    edge,
                    target_id,
                    KeyLookupRef {
                        summary: &engine.state.summary,
                        cond_index: &engine.state.cond_index,
                    },
                    &engine.state.sibling_scratch,
                );
            }
        } else if multiplicity == FieldMultiplicity::Multiple && !top.multi_field_slots.is_empty() {
            let mut inline_ctx = DescendantKeyCtx {
                state: &mut engine.state,
                edge,
            };
            keys_match::infer_inline_join_edge_key(
                &mut inline_ctx,
                target_id,
                InlineOwnerScope::Borrowed(&top.multi_field_slots),
            );
            if edge.key == EdgeKey::Unkeyed
                && frame_enclosing == EnclosingSeal::ExistsOnly
                && !engine.state.conditions.is_empty()
                && keys_summary::summary_has_user_bound(&engine.state.summary, target_id)
                    == SeenRef::Yes
            {
                edge.key = keys_match::infer_edge_key(
                    edge,
                    target_id,
                    KeyLookupRef {
                        summary: &engine.state.summary,
                        cond_index: &engine.state.cond_index,
                    },
                    &top.multi_field_slots,
                );
            }
        } else {
            // No prior multi-valued or matching field edge to key against.
        }
    } else {
        // Other axes do not infer keys in the Direct pass.
    }
}

/// Execute one `Direct`-phase step on the top frame of `engine.stack`.
pub(super) fn step_direct_phase(engine: &mut KeyInferEngine<'_, '_>) {
    let (parent_id, edge_idx, next_edge) = {
        let Some(top) = engine.stack.last_mut() else {
            return;
        };
        if let Some(edge) = top.remaining.next() {
            let idx = top.edge_cursor;
            top.edge_cursor.0 += 1;
            (top.shape_id, idx, edge)
        } else {
            top.deferred.reverse();
            top.phase = FramePhase::Sibling;
            return;
        }
    };
    let EdgeTargetId::At(target_id) =
        keys_summary::edge_target_id(&engine.state.summary, parent_id, edge_idx)
    else {
        return;
    };
    if matches!(next_edge.navigation, Navigation::After | Navigation::Before) {
        if let Some(top) = engine.stack.last_mut() {
            top.deferred.push(DeferredSiblingEdge {
                target_id,
                edge: next_edge,
            });
        }
        return;
    }
    let multiplicity = if let Navigation::Field(field) = next_edge.navigation {
        engine.state.multi_valued_fields[field]
    } else {
        FieldMultiplicity::Single
    };
    let min_watermark = min_allowed_watermark(engine, target_id, next_edge);
    let use_restricted = if min_watermark.0 == 0 {
        SeenRef::No
    } else {
        fill_restricted_owners(engine, min_watermark);
        SeenRef::Yes
    };
    let mut direct_ctx = DirectEdgeCtx {
        engine,
        edge: next_edge,
    };
    infer_direct_edge_key(&mut direct_ctx, target_id, multiplicity, use_restricted);
    let key_owner = match next_edge.key {
        EdgeKey::Equal { owner, .. } => ShapeSlot::Slot(owner),
        EdgeKey::Unkeyed => ShapeSlot::None,
    };
    let is_leaf = next_edge.target.edges.is_empty();
    let leaf_bound = if is_leaf && keys_summary::seal_binding(next_edge.seal) == SealBinding::Binds
    {
        match keys_summary::summary_direct_user_slot(&engine.state.summary, target_id) {
            ShapeSlot::Slot(slot) => vec![slot],
            ShapeSlot::None => Vec::new(),
        }
    } else {
        Vec::new()
    };
    let Some(frame) = engine.stack.last_mut() else {
        return;
    };
    if keys_summary::seal_binding(next_edge.seal) == SealBinding::Binds {
        frame.pending_post = PendingPost::Record {
            navigation: next_edge.navigation,
            seal: next_edge.seal,
            multiplicity,
            from_direct: SeenRef::Yes,
            key_owner,
            bound: leaf_bound,
        };
    }
    let child_enclosing = match (frame.enclosing, next_edge.seal) {
        (EnclosingSeal::ExistsOnly, Seal::Exists) => EnclosingSeal::ExistsOnly,
        _ => EnclosingSeal::Bounded,
    };
    let child_keyed_nested = keyed_nested_sibling(next_edge);
    if is_leaf {
        engine.state.shape_visits.0 = engine.state.shape_visits.0.saturating_add(1);
    } else {
        push_shape_frame(
            PushFrameCtx {
                engine,
                shape: &mut next_edge.target,
            },
            target_id,
            child_enclosing,
            next_edge.seal,
            child_keyed_nested,
        );
    }
}

/// Execute one `Sibling`-phase step on the top frame of `engine.stack`.
pub(super) fn step_sibling_phase(engine: &mut KeyInferEngine<'_, '_>) {
    let (deferred, frame_enclosing) = {
        let Some(top) = engine.stack.last_mut() else {
            return;
        };
        if let Some(item) = top.deferred.pop() {
            (item, top.enclosing)
        } else {
            let Some(popped) = engine.stack.pop() else {
                return;
            };
            if matches!(popped.keyed_nested, KeyedNestedScope::Active { .. }) {
                let popped_frame = engine.active_keyed_frames.pop();
                debug_assert!(
                    popped_frame.is_some(),
                    "active keyed frame stack matches popped keyed-nested frame"
                );
            }
            for slot in engine.state.undo_slots.drain(popped.watermark.0..) {
                if engine.state.owner_set.remove(&slot) {
                    let removed_pos = engine.state.owner_slot_pos.remove(&slot);
                    debug_assert!(
                        removed_pos.is_some(),
                        "owner slot position entry exists for removed owner slot"
                    );
                }
            }
            if let Some(parent) = engine.stack.last_mut()
                && let PendingPost::Record { bound, .. } = &mut parent.pending_post
            {
                *bound = popped.collected_bound;
            }
            return;
        }
    };
    let target_id = deferred.target_id;
    let next_edge = deferred.edge;
    if next_edge.key == EdgeKey::Unkeyed {
        let min_watermark = min_allowed_watermark(engine, target_id, next_edge);
        let scope = if min_watermark.0 == 0 {
            InlineOwnerScope::AllOwners
        } else {
            fill_restricted_owners(engine, min_watermark);
            InlineOwnerScope::Restricted
        };
        let mut inline_ctx = DescendantKeyCtx {
            state: &mut engine.state,
            edge: next_edge,
        };
        keys_match::infer_inline_join_edge_key(&mut inline_ctx, target_id, scope);
        if next_edge.key == EdgeKey::Unkeyed
            && frame_enclosing == EnclosingSeal::ExistsOnly
            && !engine.state.conditions.is_empty()
            && keys_summary::summary_has_user_bound(&engine.state.summary, target_id)
                == SeenRef::Yes
        {
            let allowed_owners = match scope {
                InlineOwnerScope::Restricted => &engine.state.restricted_owners,
                InlineOwnerScope::AllOwners
                | InlineOwnerScope::SiblingScratch
                | InlineOwnerScope::Borrowed(_) => &engine.state.owner_set,
            };
            next_edge.key = keys_match::infer_edge_key(
                next_edge,
                target_id,
                KeyLookupRef {
                    summary: &engine.state.summary,
                    cond_index: &engine.state.cond_index,
                },
                allowed_owners,
            );
        }
    }
    let key_owner = match next_edge.key {
        EdgeKey::Equal { owner, .. } => ShapeSlot::Slot(owner),
        EdgeKey::Unkeyed => ShapeSlot::None,
    };
    let is_leaf = next_edge.target.edges.is_empty();
    let leaf_bound = if is_leaf && keys_summary::seal_binding(next_edge.seal) == SealBinding::Binds
    {
        match keys_summary::summary_direct_user_slot(&engine.state.summary, target_id) {
            ShapeSlot::Slot(slot) => vec![slot],
            ShapeSlot::None => Vec::new(),
        }
    } else {
        Vec::new()
    };
    if let Some(frame) = engine.stack.last_mut()
        && keys_summary::seal_binding(next_edge.seal) == SealBinding::Binds
    {
        frame.pending_post = PendingPost::Record {
            navigation: next_edge.navigation,
            seal: next_edge.seal,
            multiplicity: FieldMultiplicity::Single,
            from_direct: SeenRef::No,
            key_owner,
            bound: leaf_bound,
        };
    }
    let child_enclosing = match (frame_enclosing, next_edge.seal) {
        (EnclosingSeal::ExistsOnly, Seal::Exists) => EnclosingSeal::ExistsOnly,
        _ => EnclosingSeal::Bounded,
    };
    let child_keyed_nested = keyed_nested_sibling(next_edge);
    if is_leaf {
        engine.state.shape_visits.0 = engine.state.shape_visits.0.saturating_add(1);
    } else {
        push_shape_frame(
            PushFrameCtx {
                engine,
                shape: &mut next_edge.target,
            },
            target_id,
            child_enclosing,
            next_edge.seal,
            child_keyed_nested,
        );
    }
}
