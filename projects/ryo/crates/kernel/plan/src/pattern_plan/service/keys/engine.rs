//! Iterative stack-machine state transitions for acyclic `EdgeKey::Equal` inference.

use super::super::super::schema::{EnclosingSeal, InferredEdgeKey, SlotPresence};
use super::super::super::types::{
    CaptureMode, EdgeKey, Navigation, Seal, StructuralEdge, StructuralMatch,
};
use super::cacheable::{
    RootKeyTarget, SealBinding, SeenRef, ShapeSlot, classify_key_target, seal_binding,
};
use super::descendant::DescendantKeyCtx;
use super::summary::EdgeTargetId;
use super::{
    BoundedFrameIdx, FramePhase, KeyFrame, KeyInferState, KeyedNestedScope, KeyedNestedSibling,
    PendingPost, SIBLING_NONE, SiblingSlotNode,
};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_relations::description::types::FieldMultiplicity;
use ryo_table::table::types::Count;
use std::collections::BTreeSet;

/// Combine an enclosing seal with a child edge's quantifier seal.
const fn next_seal(enclosing: EnclosingSeal, seal: Seal) -> EnclosingSeal {
    match (enclosing, seal) {
        (EnclosingSeal::ExistsOnly, Seal::Exists) => EnclosingSeal::ExistsOnly,
        _ => EnclosingSeal::Bounded,
    }
}

/// Extract the `EdgeKey::Equal` owner slot of `edge`, if keyed.
const fn edge_key_owner(key: EdgeKey) -> ShapeSlot {
    match key {
        EdgeKey::Equal { owner, .. } => ShapeSlot::Slot(owner),
        EdgeKey::Unkeyed => ShapeSlot::None,
    }
}

/// Extract the nested sibling slot if `edge` is a `KeyedNested` edge, or `Absent` otherwise.
fn keyed_nested_sibling_of(edge: &StructuralEdge) -> KeyedNestedSibling {
    match edge.key {
        EdgeKey::Equal { sibling, .. }
            if classify_key_target(&edge.target, sibling) == RootKeyTarget::Nested =>
        {
            KeyedNestedSibling::Slot(sibling)
        }
        EdgeKey::Unkeyed | EdgeKey::Equal { .. } => KeyedNestedSibling::Absent,
    }
}

/// Cohesive iterative stack engine driving acyclic `EdgeKey::Equal` inference.
pub(super) struct KeyInferEngine<'a, 'b> {
    /// Shared traversal state and precomputed tree summary.
    pub(super) state: KeyInferState<'b>,
    /// Active DFS frame stack.
    pub(super) stack: Vec<KeyFrame<'a>>,
    /// Stack indices of enclosing frames carrying `KeyedNestedScope::Active`.
    pub(super) active_keyed_frames: Vec<usize>,
}

impl<'a> KeyInferEngine<'a, '_> {
    /// Record `slot` in `owner_set`, `undo_slots`, and `owner_slot_pos` if not already visible.
    #[inline]
    fn insert_owner_slot(&mut self, slot: Count) {
        if self.state.owner_set.insert(slot) {
            let pos = self.state.undo_slots.len();
            self.state.undo_slots.push(slot);
            self.state.owner_slot_pos.extend([(slot, pos)]);
        }
    }

    /// Enter a non-leaf `StructuralMatch`, recording its capture slot and pushing its stack frame.
    pub(super) fn push_shape_frame(
        &mut self,
        shape_id: usize,
        shape: &'a mut StructuralMatch,
        enclosing: EnclosingSeal,
        entry_seal: Seal,
        keyed_nested_sibling: KeyedNestedSibling,
    ) {
        self.state.shape_visits = self.state.shape_visits.saturating_add(1);
        let watermark = self.state.undo_slots.len();
        let keyed_nested = match keyed_nested_sibling {
            KeyedNestedSibling::Slot(sibling) => KeyedNestedScope::Active {
                sibling,
                outer_watermark: watermark,
            },
            KeyedNestedSibling::Absent => KeyedNestedScope::None,
        };
        let (prev_top, prev_strict_bounded, prev_nearest_bounded) = match self.stack.last() {
            Some(parent) => (
                parent.top_keyed_watermark,
                parent.strict_bounded_keyed_watermark,
                parent.nearest_bounded_idx,
            ),
            None => (0_usize, 0_usize, BoundedFrameIdx::None),
        };
        let my_idx = self.stack.len();
        let top_keyed_watermark = match keyed_nested {
            KeyedNestedScope::Active {
                outer_watermark, ..
            } => prev_top.max(outer_watermark),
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
            CaptureMode::Project => self.insert_owner_slot(Count(0)),
            CaptureMode::Operand(index) | CaptureMode::KeyOnly(index) => {
                self.insert_owner_slot(index);
            }
            CaptureMode::Local => {}
        }
        let mut collected_bound = Vec::new();
        if let ShapeSlot::Slot(slot) = self.state.summary.direct_user_slot(shape_id) {
            collected_bound.push(slot);
        }
        if matches!(keyed_nested, KeyedNestedScope::Active { .. }) {
            self.active_keyed_frames.push(my_idx);
        }
        self.stack.push(KeyFrame {
            shape_id,
            edge_cursor: 0,
            enclosing,
            keyed_nested,
            top_keyed_watermark,
            strict_bounded_keyed_watermark,
            nearest_bounded_idx,
            watermark,
            phase: FramePhase::Direct,
            remaining: shape.edges.iter_mut(),
            deferred: Vec::new(),
            sibling_field_heads: FxHashMap::default(),
            sibling_field_nodes: Vec::new(),
            multi_field_slots: FxHashSet::default(),
            skipped_slots: BTreeSet::new(),
            collected_bound,
            pending_post: PendingPost::None,
        });
    }

    /// Compute the minimum `undo_slots` watermark permitted for `owner` in O(1) when no keyed nested scope is active.
    fn min_allowed_owner_watermark(&mut self, target_id: usize, edge: &StructuralEdge) -> usize {
        self.state.frame_inspections = self.state.frame_inspections.saturating_add(1);
        if self.active_keyed_frames.is_empty() {
            return 0_usize;
        }
        let Some(top) = self.stack.last() else {
            return 0_usize;
        };
        if edge.seal != Seal::Exists {
            return top.top_keyed_watermark;
        }
        let mut min_watermark = top.strict_bounded_keyed_watermark;
        let stop_below = match top.nearest_bounded_idx {
            BoundedFrameIdx::None => 0_usize,
            BoundedFrameIdx::At(idx) => idx,
        };
        for &frame_idx in self.active_keyed_frames.iter().rev() {
            if frame_idx < stop_below {
                break;
            }
            self.state.frame_inspections = self.state.frame_inspections.saturating_add(1);
            let Some(frame) = self.stack.get(frame_idx) else {
                break;
            };
            if let KeyedNestedScope::Active {
                sibling,
                outer_watermark,
            } = frame.keyed_nested
            {
                if outer_watermark <= min_watermark {
                    break;
                }
                if self.state.summary.slot_presence(target_id, sibling) == SlotPresence::Bound {
                    min_watermark = outer_watermark;
                    break;
                }
            }
        }
        min_watermark
    }

    /// Populate `self.state.restricted_owners` with only inner slots at or after `min_watermark`
    /// that are not skipped by any enclosing `KeyedNested` frame.
    fn fill_restricted_owners(&mut self, min_watermark: usize) {
        self.state.restricted_owners.clear();
        self.state.restricted_owners.shrink_to(64_usize);
        if let Some(tail) = self.state.undo_slots.get(min_watermark..) {
            self.state.restricted_owners.extend(tail.iter().copied());
        }
        for &frame_idx in &self.active_keyed_frames {
            self.state.frame_inspections = self.state.frame_inspections.saturating_add(1);
            if let Some(frame) = self.stack.get(frame_idx)
                && let KeyedNestedScope::Active {
                    outer_watermark, ..
                } = frame.keyed_nested
                && outer_watermark <= min_watermark
            {
                self.state.remove_skipped_slots(&frame.skipped_slots);
            }
        }
    }

    /// Apply post-child slot recording for a completed binding edge on the top frame of `self.stack`.
    pub(super) fn apply_pending_post(&mut self) {
        let pending = {
            let Some(top) = self.stack.last_mut() else {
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
            && !self.active_keyed_frames.is_empty()
        {
            let owner_pos = self.state.owner_slot_pos.get(&owner).copied();
            for &frame_idx in &self.active_keyed_frames {
                self.state.frame_inspections = self.state.frame_inspections.saturating_add(1);
                if let Some(frame) = self.stack.get_mut(frame_idx)
                    && let KeyedNestedScope::Active {
                        outer_watermark, ..
                    } = frame.keyed_nested
                {
                    let is_outer = owner_pos.is_some_and(|pos| pos < outer_watermark);
                    if is_outer || frame.skipped_slots.contains(&owner) {
                        frame.skipped_slots.extend(bound.iter().copied());
                    }
                }
            }
        }
        let Some(frame) = self.stack.last_mut() else {
            return;
        };
        frame.collected_bound.extend_from_slice(&bound);
        if from_direct == SeenRef::Yes {
            if matches!(navigation, Navigation::Field(_) | Navigation::Child)
                && seal == Seal::Exists
            {
                let mut head = match frame.sibling_field_heads.get(&navigation) {
                    Some(&existing) => existing,
                    None => SIBLING_NONE,
                };
                for &slot in &bound {
                    let node_idx = frame.sibling_field_nodes.len();
                    frame
                        .sibling_field_nodes
                        .push(SiblingSlotNode { slot, next: head });
                    head = node_idx;
                }
                if head != SIBLING_NONE {
                    frame.sibling_field_heads.extend([(navigation, head)]);
                }
                if multiplicity == FieldMultiplicity::Multiple {
                    frame.multi_field_slots.extend(bound.iter().copied());
                }
            }
            for slot in bound {
                self.insert_owner_slot(slot);
            }
        }
    }

    /// Infer an `EdgeKey::Equal` on one non-sibling (`Direct`-phase) edge against prior sibling or owner slots.
    fn infer_direct_edge_key(
        &mut self,
        edge: &mut StructuralEdge,
        target_id: usize,
        multiplicity: FieldMultiplicity,
        use_restricted: SeenRef,
    ) {
        if edge.key != EdgeKey::Unkeyed {
            return;
        }
        let Some(top) = self.stack.last() else {
            return;
        };
        let frame_enclosing = top.enclosing;
        if edge.navigation == Navigation::Descendant {
            let mut ctx = DescendantKeyCtx {
                state: &mut self.state,
                edge,
            };
            ctx.infer(target_id, frame_enclosing, use_restricted);
        } else if matches!(edge.navigation, Navigation::Field(_) | Navigation::Child)
            && frame_enclosing == EnclosingSeal::ExistsOnly
            && !self.state.conditions.is_empty()
            && self.state.summary.has_user_bound(target_id) == SeenRef::Yes
        {
            if let Some(&head) = top.sibling_field_heads.get(&edge.navigation) {
                self.state.sibling_scratch.clear();
                self.state.sibling_scratch.shrink_to(64_usize);
                let mut cur = head;
                while cur != SIBLING_NONE {
                    let Some(&node) = top.sibling_field_nodes.get(cur) else {
                        break;
                    };
                    self.state.sibling_scratch.extend([node.slot]);
                    cur = node.next;
                }
                edge.key = InferredEdgeKey::from((
                    &*edge,
                    self.state.conditions,
                    &self.state.sibling_scratch,
                ))
                .0;
            } else if multiplicity == FieldMultiplicity::Multiple
                && !top.multi_field_slots.is_empty()
            {
                edge.key =
                    InferredEdgeKey::from((&*edge, self.state.conditions, &top.multi_field_slots))
                        .0;
            } else {
                // No prior multi-valued or matching field edge to key against.
            }
        } else {
            // Other axes do not infer keys in the Direct pass.
        }
    }

    /// Advance one `Direct`-phase step on the top frame of `self.stack`.
    pub(super) fn step_direct_phase(&mut self) {
        let (parent_id, edge_idx, next_edge) = {
            let Some(top) = self.stack.last_mut() else {
                return;
            };
            if let Some(edge) = top.remaining.next() {
                let idx = top.edge_cursor;
                top.edge_cursor += 1;
                (top.shape_id, idx, edge)
            } else {
                top.deferred.reverse();
                top.phase = FramePhase::Sibling;
                return;
            }
        };
        let EdgeTargetId::At(target_id) = self.state.summary.edge_target(parent_id, edge_idx)
        else {
            return;
        };
        if matches!(next_edge.navigation, Navigation::After | Navigation::Before) {
            if let Some(top) = self.stack.last_mut() {
                top.deferred.push((target_id, next_edge));
            }
            return;
        }
        let multiplicity = if let Navigation::Field(field) = next_edge.navigation {
            self.state.multi_valued_fields.multiplicity(field)
        } else {
            FieldMultiplicity::Single
        };
        let min_watermark = self.min_allowed_owner_watermark(target_id, next_edge);
        let use_restricted = if min_watermark == 0 {
            SeenRef::No
        } else {
            self.fill_restricted_owners(min_watermark);
            SeenRef::Yes
        };
        self.infer_direct_edge_key(next_edge, target_id, multiplicity, use_restricted);
        let key_owner = edge_key_owner(next_edge.key);
        let is_leaf = next_edge.target.edges.is_empty();
        let leaf_bound = if is_leaf && seal_binding(next_edge.seal) == SealBinding::Binds {
            match self.state.summary.direct_user_slot(target_id) {
                ShapeSlot::Slot(slot) => vec![slot],
                ShapeSlot::None => Vec::new(),
            }
        } else {
            Vec::new()
        };
        let Some(frame) = self.stack.last_mut() else {
            return;
        };
        if seal_binding(next_edge.seal) == SealBinding::Binds {
            frame.pending_post = PendingPost::Record {
                navigation: next_edge.navigation,
                seal: next_edge.seal,
                multiplicity,
                from_direct: SeenRef::Yes,
                key_owner,
                bound: leaf_bound,
            };
        }
        let child_enclosing = next_seal(frame.enclosing, next_edge.seal);
        let child_keyed_nested = keyed_nested_sibling_of(next_edge);
        if is_leaf {
            self.state.shape_visits = self.state.shape_visits.saturating_add(1);
        } else {
            self.push_shape_frame(
                target_id,
                &mut next_edge.target,
                child_enclosing,
                next_edge.seal,
                child_keyed_nested,
            );
        }
    }

    /// Advance one `Sibling`-phase step on the top frame of `self.stack`.
    pub(super) fn step_sibling_phase(&mut self) {
        let (target_id, next_edge, frame_enclosing) = {
            let Some(top) = self.stack.last_mut() else {
                return;
            };
            if let Some((tid, edge)) = top.deferred.pop() {
                (tid, edge, top.enclosing)
            } else {
                let Some(popped) = self.stack.pop() else {
                    return;
                };
                if matches!(popped.keyed_nested, KeyedNestedScope::Active { .. })
                    && self.active_keyed_frames.pop().is_some()
                {
                    // Popped active keyed nested scope index.
                }
                for slot in self.state.undo_slots.drain(popped.watermark..) {
                    if self.state.owner_set.remove(&slot)
                        && self.state.owner_slot_pos.remove(&slot).is_some()
                    {
                        // Unwound owner slot position.
                    }
                }
                if let Some(parent) = self.stack.last_mut()
                    && let PendingPost::Record { bound, .. } = &mut parent.pending_post
                {
                    *bound = popped.collected_bound;
                }
                return;
            }
        };
        if next_edge.key == EdgeKey::Unkeyed
            && frame_enclosing == EnclosingSeal::ExistsOnly
            && !self.state.conditions.is_empty()
            && self.state.summary.has_user_bound(target_id) == SeenRef::Yes
        {
            let min_watermark = self.min_allowed_owner_watermark(target_id, next_edge);
            if min_watermark != 0 {
                self.fill_restricted_owners(min_watermark);
            }
            let allowed_owners = if min_watermark == 0 {
                &self.state.owner_set
            } else {
                &self.state.restricted_owners
            };
            next_edge.key =
                InferredEdgeKey::from((&*next_edge, self.state.conditions, allowed_owners)).0;
        }
        let key_owner = edge_key_owner(next_edge.key);
        let is_leaf = next_edge.target.edges.is_empty();
        let leaf_bound = if is_leaf && seal_binding(next_edge.seal) == SealBinding::Binds {
            match self.state.summary.direct_user_slot(target_id) {
                ShapeSlot::Slot(slot) => vec![slot],
                ShapeSlot::None => Vec::new(),
            }
        } else {
            Vec::new()
        };
        if let Some(frame) = self.stack.last_mut()
            && seal_binding(next_edge.seal) == SealBinding::Binds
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
        let child_enclosing = next_seal(frame_enclosing, next_edge.seal);
        let child_keyed_nested = keyed_nested_sibling_of(next_edge);
        if is_leaf {
            self.state.shape_visits = self.state.shape_visits.saturating_add(1);
        } else {
            self.push_shape_frame(
                target_id,
                &mut next_edge.target,
                child_enclosing,
                next_edge.seal,
                child_keyed_nested,
            );
        }
    }
}
