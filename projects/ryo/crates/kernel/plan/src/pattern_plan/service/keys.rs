//! Acyclic `EdgeKey::Equal` inference for sibling, multi-valued field, and descendant edges.

use super::super::schema::{BoundSlots, EnclosingSeal, InferredEdgeKey, KeyIndexability};
use super::super::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, MatchCondition, MatchElement, MatchProperty,
    Navigation, Seal, StructuralEdge, StructuralMatch, StructuralTest, WrapperField,
};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_relations::description::types::{FieldMultiplicity, MultiValuedFields};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::fmt::Write as _;
use std::slice::IterMut;

/// Active traversal phase within one `StructuralMatch` frame.
#[derive(Clone, Copy, PartialEq, Eq)]
enum FramePhase {
    /// Processing non-`After`/`Before` edges and deferring sibling edges.
    Direct,
    /// Processing deferred `After`/`Before` edges against all direct-edge slots.
    Sibling,
}

/// Whether an intermediate path inside a keyed descendant edge can fan out across multiple nodes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PathFanout {
    /// Every edge along the path visits at most one candidate.
    Single,
    /// At least one edge along the path may visit multiple candidates.
    Multiple,
}

/// Whether a descendant edge target already exports user captures before key inference.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TargetExportState {
    /// Target has no user-bound captures; it lowers as a short-circuiting probe.
    ProbeOnly,
    /// Target exports at least one user-bound capture.
    Exporting,
}

/// Result of searching a single shape's inline `StructuralTest::Join` list for an indexable equality.
enum InlineJoinFound {
    /// No eligible inline equality join was found on this shape.
    Absent,
    /// Found an eligible inline equality join at `test_idx`.
    Found {
        /// Index of the promoted `StructuralTest::Join` inside `shape.tests`.
        test_idx: usize,
        /// Already-bound enclosing or prior-sibling owner slot.
        owner: Count,
        /// Shared indexable property.
        property: MatchProperty,
    },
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

/// Allocate or reuse a dense capture slot on `shape` for an inferred inline `EdgeKey::Equal`.
fn ensure_inline_key_slot(names: &mut Vec<WordText>, shape: &mut StructuralMatch) -> Count {
    match shape.capture {
        CaptureMode::Project => Count(0),
        CaptureMode::Operand(index) => index,
        CaptureMode::Local => {
            let index = Count::from(names.len());
            let mut label = String::with_capacity(24);
            label.push_str("__key_slot_");
            if write!(label, "{}", usize::from(index)).is_err() {
                // Writing to an in-memory String is infallible.
            }
            names.push(WordText::from(label));
            shape.capture = CaptureMode::Operand(index);
            index
        }
    }
}

/// Classify whether navigating `edge` can visit multiple candidates per owner element.
fn nested_edge_fanout(edge: &StructuralEdge, multi_valued_fields: MultiValuedFields) -> PathFanout {
    let through_multi = match &edge.through {
        EdgePath::Direct | EdgePath::Outside(_) => false,
        EdgePath::Through(wrapper) => {
            multi_valued_fields.multiplicity(wrapper.field) == FieldMultiplicity::Multiple
        }
        EdgePath::ThroughAny(branches) => branches.iter().any(|branch| match branch.field {
            WrapperField::Any => true,
            WrapperField::Field(field) => {
                multi_valued_fields.multiplicity(field) == FieldMultiplicity::Multiple
            }
        }),
    };
    let is_multi_field = matches!(
        edge.navigation,
        Navigation::Field(field)
            if multi_valued_fields.multiplicity(field) == FieldMultiplicity::Multiple
    );
    if matches!(
        edge.navigation,
        Navigation::Descendant
            | Navigation::Child
            | Navigation::After
            | Navigation::Before
            | Navigation::Ancestor
    ) || through_multi
        || is_multi_field
    {
        PathFanout::Multiple
    } else {
        PathFanout::Single
    }
}

/// Find the first inline `StructuralTest::Join` equality on `shape` eligible for a descendant key.
fn find_inline_desc_join(shape: &StructuralMatch, owner_set: &FxHashSet<Count>) -> InlineJoinFound {
    if shape
        .tests
        .iter()
        .any(|test| matches!(test, StructuralTest::Capture(_)))
    {
        return InlineJoinFound::Absent;
    }
    for (test_idx, test) in shape.tests.iter().enumerate() {
        let StructuralTest::Join {
            other_slot,
            other_prop,
            self_prop,
            comparison: Comparison::Equal,
        } = test
        else {
            continue;
        };
        if self_prop != other_prop
            || *self_prop == MatchProperty::FieldIndex
            || KeyIndexability::from(*self_prop) != KeyIndexability::Indexable
            || !owner_set.contains(other_slot)
        {
            continue;
        }
        return InlineJoinFound::Found {
            test_idx,
            owner: *other_slot,
            property: *self_prop,
        };
    }
    InlineJoinFound::Absent
}

/// Promote a nested inline `StructuralTest::Join` along `Seal::Exists` edges inside a descendant target.
fn promote_nested_desc_inline_join(
    target: &mut StructuralMatch,
    owner_set: &FxHashSet<Count>,
    multi_valued_fields: MultiValuedFields,
    export_state: TargetExportState,
    names: &mut Vec<WordText>,
) -> EdgeKey {
    let mut stack: Vec<(&mut StructuralMatch, PathFanout)> = target
        .edges
        .iter_mut()
        .rev()
        .filter(|child| child.seal == Seal::Exists && child.key == EdgeKey::Unkeyed)
        .map(|child| {
            let fanout = nested_edge_fanout(child, multi_valued_fields);
            (&mut child.target, fanout)
        })
        .collect();
    while let Some((cur, path_fanout)) = stack.pop() {
        let local_safe = cur.capture != CaptureMode::Local
            || export_state == TargetExportState::ProbeOnly
            || path_fanout == PathFanout::Single;
        if local_safe
            && let InlineJoinFound::Found {
                test_idx,
                owner,
                property,
            } = find_inline_desc_join(cur, owner_set)
        {
            let sibling = ensure_inline_key_slot(names, cur);
            drop(cur.tests.remove(test_idx));
            return EdgeKey::Equal {
                sibling,
                owner,
                property,
            };
        }
        for child in cur.edges.iter_mut().rev() {
            if child.seal == Seal::Exists && child.key == EdgeKey::Unkeyed {
                let next_fanout = if path_fanout == PathFanout::Multiple
                    || nested_edge_fanout(child, multi_valued_fields) == PathFanout::Multiple
                {
                    PathFanout::Multiple
                } else {
                    PathFanout::Single
                };
                stack.push((&mut child.target, next_fanout));
            }
        }
    }
    EdgeKey::Unkeyed
}

/// Infer an acyclic `EdgeKey::Equal` on a node-only `Navigation::Descendant` edge.
///
/// Prefers `KeyedRoot` inline joins, then top-level `where` equalities (when `ExistsOnly`),
/// and finally `KeyedNested` inline joins along `Seal::Exists` edges.
fn infer_descendant_edge_key(
    edge: &mut StructuralEdge,
    conditions: &[MatchCondition],
    enclosing: EnclosingSeal,
    owner_set: &FxHashSet<Count>,
    multi_valued_fields: MultiValuedFields,
    names: &mut Vec<WordText>,
) {
    if edge.target.element != MatchElement::Node {
        return;
    }
    if let InlineJoinFound::Found {
        owner, property, ..
    } = find_inline_desc_join(&edge.target, owner_set)
    {
        let sibling = ensure_inline_key_slot(names, &mut edge.target);
        edge.key = EdgeKey::Equal {
            sibling,
            owner,
            property,
        };
        return;
    }
    if enclosing == EnclosingSeal::ExistsOnly && edge.seal == Seal::Exists {
        let inferred = InferredEdgeKey::from((&*edge, conditions, owner_set)).0;
        if inferred != EdgeKey::Unkeyed {
            edge.key = inferred;
            return;
        }
    }
    let export_state = if BoundSlots::from(&edge.target).0.is_empty() {
        TargetExportState::ProbeOnly
    } else {
        TargetExportState::Exporting
    };
    edge.key = promote_nested_desc_inline_join(
        &mut edge.target,
        owner_set,
        multi_valued_fields,
        export_state,
        names,
    );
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

/// Infer an `EdgeKey::Equal` on one non-sibling (`Direct`-phase) edge against prior sibling or owner slots.
fn infer_direct_edge_key(
    edge: &mut StructuralEdge,
    frame: &KeyFrame<'_>,
    multiplicity: FieldMultiplicity,
    conditions: &[MatchCondition],
    owner_set: &FxHashSet<Count>,
    multi_valued_fields: MultiValuedFields,
    names: &mut Vec<WordText>,
) {
    if edge.key != EdgeKey::Unkeyed {
        return;
    }
    if edge.navigation == Navigation::Descendant {
        infer_descendant_edge_key(
            edge,
            conditions,
            frame.enclosing,
            owner_set,
            multi_valued_fields,
            names,
        );
    } else if matches!(edge.navigation, Navigation::Field(_) | Navigation::Child)
        && frame.enclosing == EnclosingSeal::ExistsOnly
    {
        if let Some(prior_slots) = frame.sibling_field_slots.get(&edge.navigation) {
            edge.key = InferredEdgeKey::from((&*edge, conditions, prior_slots)).0;
        } else if multiplicity == FieldMultiplicity::Multiple && !frame.multi_field_slots.is_empty()
        {
            edge.key = InferredEdgeKey::from((&*edge, conditions, &frame.multi_field_slots)).0;
        } else {
            // No prior multi-valued or matching field edge to key against.
        }
    } else {
        // Other axes do not infer keys in the Direct pass.
    }
}

/// Infer `EdgeKey::Equal` strictly acyclically on existential `After`/`Before`, multi-valued field, and `Descendant` edges.
pub(super) fn infer_edge_keys(
    shape: &mut StructuralMatch,
    conditions: &[MatchCondition],
    enclosing: EnclosingSeal,
    multi_valued_fields: MultiValuedFields,
    names: &mut Vec<WordText>,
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
                    let prior_bound = if edge.seal == Seal::Absent {
                        Vec::new()
                    } else {
                        BoundSlots::from(&edge.target).0
                    };
                    infer_direct_edge_key(
                        edge,
                        frame,
                        multiplicity,
                        conditions,
                        &owner_set,
                        multi_valued_fields,
                        names,
                    );
                    if edge.seal != Seal::Absent {
                        frame.pending_post = PendingPost::Record {
                            navigation: edge.navigation,
                            seal: edge.seal,
                            multiplicity,
                            bound: prior_bound,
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
