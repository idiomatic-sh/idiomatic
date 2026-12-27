//! Acyclic `EdgeKey::Equal` inference for sibling and multi-valued field edges.

use super::super::schema::{BoundSlots, EnclosingSeal, InferredEdgeKey};
use super::super::types::{
    CaptureMode, EdgeKey, MatchCondition, Navigation, Seal, StructuralEdge, StructuralMatch,
};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_relations::description::types::{FieldMultiplicity, MultiValuedFields};
use ryo_table::table::types::Count;
use std::slice::IterMut;

/// Active traversal phase within one `StructuralMatch` frame.
#[derive(Clone, Copy, PartialEq, Eq)]
enum FramePhase {
    /// Processing non-`After`/`Before` edges and deferring sibling edges.
    Direct,
    /// Processing deferred `After`/`Before` edges against all direct-edge slots.
    Sibling,
}

/// Post-child slot registration applied after returning from a direct-edge target.
enum PendingPost {
    /// No pending post-child update.
    None,
    /// Register bound slots from a completed direct edge.
    Record {
        /// Navigation axis of the completed direct edge.
        navigation: Navigation,
        /// Quantifier seal of the completed direct edge.
        seal: Seal,
        /// Multiplicity of the completed field navigation, if applicable.
        multiplicity: FieldMultiplicity,
        /// Non-`Absent` capture slots bound inside the edge target.
        bound: Vec<Count>,
    },
}

/// Explicit stack frame for iterative acyclic `EdgeKey` inference.
struct KeyFrame<'a> {
    /// Enclosing seal context for this shape.
    enclosing: EnclosingSeal,
    /// Undo log watermark to unwind `owner_set` when this frame exits.
    watermark: usize,
    /// Current pass phase over `edges`.
    phase: FramePhase,
    /// Remaining unvisited edges during the `Direct` pass.
    remaining: IterMut<'a, StructuralEdge>,
    /// Deferred `After`/`Before` edges processed in reverse pop order during `Sibling`.
    deferred: Vec<&'a mut StructuralEdge>,
    /// Prior positive sibling slots grouped by `Navigation` for O(1) lookup.
    sibling_field_slots: FxHashMap<Navigation, FxHashSet<Count>>,
    /// Prior positive slots bound under any multi-valued field edge.
    multi_field_slots: FxHashSet<Count>,
    /// Deferred slot recording to apply once the active direct-edge child completes.
    pending_post: PendingPost,
}

/// Combine an enclosing seal with a child edge's quantifier seal.
const fn next_seal(enclosing: EnclosingSeal, seal: Seal) -> EnclosingSeal {
    match (enclosing, seal) {
        (EnclosingSeal::ExistsOnly, Seal::Exists) => EnclosingSeal::ExistsOnly,
        _ => EnclosingSeal::Bounded,
    }
}

/// Record one newly inserted owner slot onto `owner_set` and the undo trail.
fn push_owner_slot(owner_set: &mut FxHashSet<Count>, undo_slots: &mut Vec<Count>, slot: Count) {
    if owner_set.insert(slot) {
        undo_slots.push(slot);
    }
}

/// Enter a non-leaf `StructuralMatch`, recording its capture slot and returning its stack frame.
fn enter_shape<'a>(
    shape: &'a mut StructuralMatch,
    enclosing: EnclosingSeal,
    owner_set: &mut FxHashSet<Count>,
    undo_slots: &mut Vec<Count>,
) -> KeyFrame<'a> {
    let watermark = undo_slots.len();
    match shape.capture {
        CaptureMode::Project => push_owner_slot(owner_set, undo_slots, Count(0)),
        CaptureMode::Operand(index) => push_owner_slot(owner_set, undo_slots, index),
        CaptureMode::Local => {}
    }
    KeyFrame {
        enclosing,
        watermark,
        phase: FramePhase::Direct,
        remaining: shape.edges.iter_mut(),
        deferred: Vec::new(),
        sibling_field_slots: FxHashMap::default(),
        multi_field_slots: FxHashSet::default(),
        pending_post: PendingPost::None,
    }
}

/// Apply post-child slot recording for a completed non-`After`/`Before` edge.
fn apply_pending_post(
    frame: &mut KeyFrame<'_>,
    owner_set: &mut FxHashSet<Count>,
    undo_slots: &mut Vec<Count>,
) {
    let PendingPost::Record {
        navigation,
        seal,
        multiplicity,
        bound,
    } = std::mem::replace(&mut frame.pending_post, PendingPost::None)
    else {
        return;
    };
    if matches!(navigation, Navigation::Field(_) | Navigation::Child) && seal == Seal::Exists {
        frame
            .sibling_field_slots
            .entry(navigation)
            .or_default()
            .extend(bound.iter().copied());
        if multiplicity == FieldMultiplicity::Multiple {
            frame.multi_field_slots.extend(bound.iter().copied());
        }
    }
    for slot in bound {
        push_owner_slot(owner_set, undo_slots, slot);
    }
}

/// Unwind owner slots inserted by a finished stack frame.
fn unwind_owners(owner_set: &mut FxHashSet<Count>, undo_slots: &mut Vec<Count>, watermark: usize) {
    for slot in undo_slots.drain(watermark..) {
        if owner_set.remove(&slot) {
            // Unwound a slot inserted by this frame.
        }
    }
}

/// Infer `EdgeKey::Equal` strictly acyclically on existential `After`/`Before` and multi-valued field edges.
pub(super) fn infer_edge_keys(
    shape: &mut StructuralMatch,
    conditions: &[MatchCondition],
    enclosing: EnclosingSeal,
    multi_valued_fields: MultiValuedFields,
) {
    if shape.edges.is_empty() {
        return;
    }
    let mut owner_set = FxHashSet::default();
    let mut undo_slots = Vec::new();
    let mut stack = vec![enter_shape(
        shape,
        enclosing,
        &mut owner_set,
        &mut undo_slots,
    )];
    while let Some(frame) = stack.last_mut() {
        apply_pending_post(frame, &mut owner_set, &mut undo_slots);
        match frame.phase {
            FramePhase::Direct => {
                if let Some(edge) = frame.remaining.next() {
                    if matches!(edge.navigation, Navigation::After | Navigation::Before) {
                        frame.deferred.push(edge);
                        continue;
                    }
                    let multiplicity = if let Navigation::Field(field) = edge.navigation {
                        multi_valued_fields.multiplicity(field)
                    } else {
                        FieldMultiplicity::Single
                    };
                    if matches!(edge.navigation, Navigation::Field(_) | Navigation::Child)
                        && edge.key == EdgeKey::Unkeyed
                        && frame.enclosing == EnclosingSeal::ExistsOnly
                    {
                        if let Some(prior_slots) = frame.sibling_field_slots.get(&edge.navigation) {
                            edge.key = InferredEdgeKey::from((&*edge, conditions, prior_slots)).0;
                        } else if multiplicity == FieldMultiplicity::Multiple
                            && !frame.multi_field_slots.is_empty()
                        {
                            edge.key = InferredEdgeKey::from((
                                &*edge,
                                conditions,
                                &frame.multi_field_slots,
                            ))
                            .0;
                        } else {
                            // No prior multi-valued or matching field edge to key against.
                        }
                    }
                    if edge.seal != Seal::Absent {
                        frame.pending_post = PendingPost::Record {
                            navigation: edge.navigation,
                            seal: edge.seal,
                            multiplicity,
                            bound: BoundSlots::from(&edge.target).0,
                        };
                    }
                    let child_enclosing = next_seal(frame.enclosing, edge.seal);
                    if !edge.target.edges.is_empty() {
                        let child_frame = enter_shape(
                            &mut edge.target,
                            child_enclosing,
                            &mut owner_set,
                            &mut undo_slots,
                        );
                        stack.push(child_frame);
                    }
                } else {
                    frame.deferred.reverse();
                    frame.phase = FramePhase::Sibling;
                }
            }
            FramePhase::Sibling => {
                if let Some(edge) = frame.deferred.pop() {
                    if edge.key == EdgeKey::Unkeyed && frame.enclosing == EnclosingSeal::ExistsOnly
                    {
                        edge.key = InferredEdgeKey::from((&*edge, conditions, &owner_set)).0;
                    }
                    let child_enclosing = next_seal(frame.enclosing, edge.seal);
                    if !edge.target.edges.is_empty() {
                        let child_frame = enter_shape(
                            &mut edge.target,
                            child_enclosing,
                            &mut owner_set,
                            &mut undo_slots,
                        );
                        stack.push(child_frame);
                    }
                } else {
                    let watermark = frame.watermark;
                    drop(stack.pop());
                    unwind_owners(&mut owner_set, &mut undo_slots, watermark);
                }
            }
        }
    }
}
