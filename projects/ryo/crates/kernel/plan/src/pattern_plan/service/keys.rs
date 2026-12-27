//! Acyclic `EdgeKey::Equal` inference for sibling, multi-valued field, and descendant edges.

mod cacheable;

use self::cacheable::{
    RootKeyTarget, SealBinding, SeenRef, TargetCacheability, analyze_nested_desc_cacheability,
    classify_key_target, seal_binding,
};
use super::super::schema::{
    BoundSlots, EnclosingSeal, InferredEdgeKey, KeyIndexability, SlotPresence,
};
use super::super::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, MatchCondition, MatchElement, MatchProperty,
    Navigation, Seal, StructuralEdge, StructuralMatch, StructuralTest, WrapperField,
};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_relations::description::types::{FieldMultiplicity, MultiValuedFields};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::collections::BTreeSet;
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

/// Whether a `StructuralMatch` frame is the root target of an enclosing `KeyedNested` edge.
#[derive(Clone, Copy, PartialEq, Eq)]
enum KeyedNestedScope {
    /// Frame is not the target of an enclosing `KeyedNested` edge.
    None,
    /// Frame is the target of an enclosing `KeyedNested` edge keying on `sibling`.
    /// Any owner slot in `undo_slots[..outer_watermark]` is an outer slot relative to this target.
    Active {
        /// Nested capture slot keyed by the enclosing `KeyedNested` edge.
        sibling: Count,
        /// Undo-log watermark at entry to this target before binding its own slots.
        outer_watermark: usize,
    },
}

/// Optional nested sibling slot carried by a `KeyedNested` edge into its child frame.
#[derive(Clone, Copy, PartialEq, Eq)]
enum KeyedNestedSibling {
    /// Edge is unkeyed or `KeyedRoot`.
    Absent,
    /// Edge is `KeyedNested` keying on `Count`.
    Slot(Count),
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

/// Result of locating a nested inline `StructuralTest::Join` to promote onto a descendant edge.
enum PromotedInlineJoin<'a> {
    /// No promotable nested inline equality join was found.
    Absent,
    /// Found a promotable join on `shape` at `test_idx`.
    Found {
        /// Shape owning the promoted inline join.
        shape: &'a mut StructuralMatch,
        /// Index of the promoted join inside `shape.tests`.
        test_idx: usize,
        /// Already-bound owner slot.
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
        /// Binding-seal capture slots bound inside the edge target.
        bound: Vec<Count>,
    },
}

/// Explicit stack frame for iterative acyclic `EdgeKey` inference.
struct KeyFrame<'a> {
    /// Enclosing seal context for this shape.
    enclosing: EnclosingSeal,
    /// Seal of the edge that entered this shape (`Seal::Exists` for root).
    entry_seal: Seal,
    /// Enclosing `KeyedNested` scope if this frame is the target of a `KeyedNested` edge.
    keyed_nested: KeyedNestedScope,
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
    /// Slots bound by inner edges keyed on an outer/skipped slot relative to this `KeyedNested` frame.
    skipped_slots: BTreeSet<Count>,
    /// Deferred slot recording to apply once the active direct-edge child completes.
    pending_post: PendingPost,
}

/// Shared mutable state threaded through iterative `infer_edge_keys` traversal.
struct KeyInferState<'a> {
    /// Clause-level `where` conditions.
    conditions: &'a [MatchCondition],
    /// Provider multi-valued field contract.
    multi_valued_fields: MultiValuedFields,
    /// Mutable slot-name table for allocating synthetic `KeyOnly` slots.
    names: &'a mut Vec<WordText>,
    /// Currently visible owner slots.
    owner_set: FxHashSet<Count>,
    /// Reusable scratch set for restricted inner-only owner views inside `KeyedNested` scopes.
    restricted_owners: FxHashSet<Count>,
    /// Chronological undo trail of slots inserted into `owner_set`.
    undo_slots: Vec<Count>,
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
        CaptureMode::Operand(index) | CaptureMode::KeyOnly(index) => index,
        CaptureMode::Local => {
            let index = Count::from(names.len());
            let mut label = String::with_capacity(24);
            label.push_str("__key_slot_");
            if write!(label, "{}", usize::from(index)).is_err() {
                // Writing to an in-memory String is infallible.
            }
            names.push(WordText::from(label));
            shape.capture = CaptureMode::KeyOnly(index);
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

/// Push `Seal::Exists` unkeyed children of `cur` onto the nested-join search worklist.
fn push_nested_exists_children<'a>(
    cur: &'a mut StructuralMatch,
    path_fanout: PathFanout,
    multi_valued_fields: MultiValuedFields,
    stack: &mut Vec<(&'a mut StructuralMatch, PathFanout)>,
) {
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

/// Promote a nested inline `StructuralTest::Join` along `Seal::Exists` edges inside a descendant target.
fn promote_nested_desc_inline_join(
    target: &mut StructuralMatch,
    owner_set: &FxHashSet<Count>,
    multi_valued_fields: MultiValuedFields,
    export_state: TargetExportState,
    names: &mut Vec<WordText>,
) -> EdgeKey {
    let mut stack: Vec<(&mut StructuralMatch, PathFanout)> = Vec::new();
    push_nested_exists_children(target, PathFanout::Single, multi_valued_fields, &mut stack);
    let mut matched = PromotedInlineJoin::Absent;
    while let Some((cur, path_fanout)) = stack.pop() {
        let local_safe = matches!(cur.capture, CaptureMode::Project | CaptureMode::Operand(_))
            || export_state == TargetExportState::ProbeOnly
            || path_fanout == PathFanout::Single;
        if local_safe
            && let InlineJoinFound::Found {
                test_idx,
                owner,
                property,
            } = find_inline_desc_join(cur, owner_set)
        {
            matched = PromotedInlineJoin::Found {
                shape: cur,
                test_idx,
                owner,
                property,
            };
            break;
        }
        push_nested_exists_children(cur, path_fanout, multi_valued_fields, &mut stack);
    }
    let PromotedInlineJoin::Found {
        shape: cur,
        test_idx,
        owner,
        property,
    } = matched
    else {
        return EdgeKey::Unkeyed;
    };
    let sibling = ensure_inline_key_slot(names, cur);
    drop(cur.tests.remove(test_idx));
    EdgeKey::Equal {
        sibling,
        owner,
        property,
    }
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
    let summary = analyze_nested_desc_cacheability(&edge.target, owner_set, conditions);
    if enclosing == EnclosingSeal::ExistsOnly && edge.seal == Seal::Exists {
        let inferred = InferredEdgeKey::from((&*edge, conditions, owner_set)).0;
        if let EdgeKey::Equal { sibling, .. } = inferred {
            let root = classify_key_target(&edge.target, sibling) == RootKeyTarget::Root;
            let nested_safe = summary.bounded_ok == TargetCacheability::Cacheable
                && !summary.cardinality_slots.contains(&sibling);
            if root || nested_safe {
                edge.key = inferred;
                return;
            }
        }
    }
    if summary.bounded_ok == TargetCacheability::Uncacheable {
        return;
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

/// Compute the minimum `undo_slots` watermark permitted for `owner` when inferring a key on `edge`.
fn min_allowed_owner_watermark(stack: &[KeyFrame<'_>], edge: &StructuralEdge) -> usize {
    let mut min_watermark = 0_usize;
    let mut crossed_bounded = if edge.seal == Seal::Exists {
        SeenRef::No
    } else {
        SeenRef::Yes
    };
    for frame in stack.iter().rev() {
        if let KeyedNestedScope::Active {
            sibling,
            outer_watermark,
        } = frame.keyed_nested
            && (crossed_bounded == SeenRef::Yes
                || SlotPresence::from((&edge.target, sibling)) == SlotPresence::Bound)
        {
            min_watermark = min_watermark.max(outer_watermark);
        }
        if frame.entry_seal != Seal::Exists {
            crossed_bounded = SeenRef::Yes;
        }
    }
    min_watermark
}

/// Populate `restricted` with only inner slots at or after `min_watermark` not skipped by any active `KeyedNested` frame.
fn fill_restricted_owners(
    stack: &[KeyFrame<'_>],
    undo_slots: &[Count],
    min_watermark: usize,
    restricted: &mut FxHashSet<Count>,
) {
    restricted.clear();
    if let Some(tail) = undo_slots.get(min_watermark..) {
        restricted.extend(tail.iter().copied());
    }
    for frame in stack {
        if let KeyedNestedScope::Active {
            outer_watermark, ..
        } = frame.keyed_nested
            && outer_watermark <= min_watermark
        {
            remove_skipped_from_set(restricted, &frame.skipped_slots);
        }
    }
}

/// Remove every slot in `skipped` from `restricted`.
fn remove_skipped_from_set(restricted: &mut FxHashSet<Count>, skipped: &BTreeSet<Count>) {
    for slot in skipped {
        if restricted.remove(slot) {
            // Excluded skipped-producer slot from restricted owner set.
        }
    }
}

/// Record `bound` as skipped in every enclosing `KeyedNested` frame for which `owner` is outer or already skipped.
fn record_skipped_producer_slots(
    stack: &mut [KeyFrame<'_>],
    undo_slots: &[Count],
    owner: Count,
    bound: &[Count],
) {
    let owner_pos = undo_slots.iter().position(|slot| *slot == owner);
    for frame in stack.iter_mut() {
        if let KeyedNestedScope::Active {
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

/// Enter a non-leaf `StructuralMatch`, recording its capture slot and returning its stack frame.
fn enter_shape<'a>(
    shape: &'a mut StructuralMatch,
    enclosing: EnclosingSeal,
    entry_seal: Seal,
    keyed_nested_sibling: KeyedNestedSibling,
    owner_set: &mut FxHashSet<Count>,
    undo_slots: &mut Vec<Count>,
) -> KeyFrame<'a> {
    let watermark = undo_slots.len();
    let keyed_nested = match keyed_nested_sibling {
        KeyedNestedSibling::Slot(sibling) => KeyedNestedScope::Active {
            sibling,
            outer_watermark: watermark,
        },
        KeyedNestedSibling::Absent => KeyedNestedScope::None,
    };
    match shape.capture {
        CaptureMode::Project => push_owner_slot(owner_set, undo_slots, Count(0)),
        CaptureMode::Operand(index) | CaptureMode::KeyOnly(index) => {
            push_owner_slot(owner_set, undo_slots, index);
        }
        CaptureMode::Local => {}
    }
    KeyFrame {
        enclosing,
        entry_seal,
        keyed_nested,
        watermark,
        phase: FramePhase::Direct,
        remaining: shape.edges.iter_mut(),
        deferred: Vec::new(),
        sibling_field_slots: FxHashMap::default(),
        multi_field_slots: FxHashSet::default(),
        skipped_slots: BTreeSet::new(),
        pending_post: PendingPost::None,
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
    use_restricted: SeenRef,
    state: &mut KeyInferState<'_>,
) {
    if edge.key != EdgeKey::Unkeyed {
        return;
    }
    if edge.navigation == Navigation::Descendant {
        let allowed_owners = if use_restricted == SeenRef::Yes {
            &state.restricted_owners
        } else {
            &state.owner_set
        };
        infer_descendant_edge_key(
            edge,
            state.conditions,
            frame.enclosing,
            allowed_owners,
            state.multi_valued_fields,
            state.names,
        );
    } else if matches!(edge.navigation, Navigation::Field(_) | Navigation::Child)
        && frame.enclosing == EnclosingSeal::ExistsOnly
    {
        if let Some(prior_slots) = frame.sibling_field_slots.get(&edge.navigation) {
            edge.key = InferredEdgeKey::from((&*edge, state.conditions, prior_slots)).0;
        } else if multiplicity == FieldMultiplicity::Multiple && !frame.multi_field_slots.is_empty()
        {
            edge.key =
                InferredEdgeKey::from((&*edge, state.conditions, &frame.multi_field_slots)).0;
        } else {
            // No prior multi-valued or matching field edge to key against.
        }
    } else {
        // Other axes do not infer keys in the Direct pass.
    }
}

/// Advance one `Direct`-phase step on the top frame of `stack`.
fn step_direct_phase(stack: &mut Vec<KeyFrame<'_>>, state: &mut KeyInferState<'_>) {
    let next_edge = {
        let Some(top) = stack.last_mut() else {
            return;
        };
        if let Some(edge) = top.remaining.next() {
            edge
        } else {
            top.deferred.reverse();
            top.phase = FramePhase::Sibling;
            return;
        }
    };
    if matches!(next_edge.navigation, Navigation::After | Navigation::Before) {
        if let Some(top) = stack.last_mut() {
            top.deferred.push(next_edge);
        }
        return;
    }
    let multiplicity = if let Navigation::Field(field) = next_edge.navigation {
        state.multi_valued_fields.multiplicity(field)
    } else {
        FieldMultiplicity::Single
    };
    let prior_bound = if seal_binding(next_edge.seal) == SealBinding::NonBinding {
        Vec::new()
    } else {
        BoundSlots::from(&next_edge.target).0
    };
    let min_watermark = min_allowed_owner_watermark(stack, next_edge);
    let use_restricted = if min_watermark == 0 {
        SeenRef::No
    } else {
        fill_restricted_owners(
            stack,
            &state.undo_slots,
            min_watermark,
            &mut state.restricted_owners,
        );
        SeenRef::Yes
    };
    let Some(top) = stack.last_mut() else {
        return;
    };
    infer_direct_edge_key(next_edge, top, multiplicity, use_restricted, state);
    if let EdgeKey::Equal { owner, .. } = next_edge.key
        && !prior_bound.is_empty()
    {
        record_skipped_producer_slots(stack, &state.undo_slots, owner, &prior_bound);
    }
    let Some(frame) = stack.last_mut() else {
        return;
    };
    if seal_binding(next_edge.seal) == SealBinding::Binds {
        frame.pending_post = PendingPost::Record {
            navigation: next_edge.navigation,
            seal: next_edge.seal,
            multiplicity,
            bound: prior_bound,
        };
    }
    let child_enclosing = next_seal(frame.enclosing, next_edge.seal);
    let child_keyed_nested = keyed_nested_sibling_of(next_edge);
    if !next_edge.target.edges.is_empty() {
        let child_frame = enter_shape(
            &mut next_edge.target,
            child_enclosing,
            next_edge.seal,
            child_keyed_nested,
            &mut state.owner_set,
            &mut state.undo_slots,
        );
        stack.push(child_frame);
    }
}

/// Advance one `Sibling`-phase step on the top frame of `stack`.
fn step_sibling_phase(stack: &mut Vec<KeyFrame<'_>>, state: &mut KeyInferState<'_>) {
    let (next_edge, frame_enclosing) = {
        let Some(top) = stack.last_mut() else {
            return;
        };
        if let Some(edge) = top.deferred.pop() {
            (edge, top.enclosing)
        } else {
            let watermark = top.watermark;
            drop(stack.pop());
            unwind_owners(&mut state.owner_set, &mut state.undo_slots, watermark);
            return;
        }
    };
    if next_edge.key == EdgeKey::Unkeyed && frame_enclosing == EnclosingSeal::ExistsOnly {
        let min_watermark = min_allowed_owner_watermark(stack, next_edge);
        let allowed_owners = if min_watermark == 0 {
            &state.owner_set
        } else {
            fill_restricted_owners(
                stack,
                &state.undo_slots,
                min_watermark,
                &mut state.restricted_owners,
            );
            &state.restricted_owners
        };
        next_edge.key = InferredEdgeKey::from((&*next_edge, state.conditions, allowed_owners)).0;
        if let EdgeKey::Equal { owner, .. } = next_edge.key
            && seal_binding(next_edge.seal) == SealBinding::Binds
        {
            let bound = BoundSlots::from(&next_edge.target).0;
            record_skipped_producer_slots(stack, &state.undo_slots, owner, &bound);
        }
    }
    let child_enclosing = next_seal(frame_enclosing, next_edge.seal);
    let child_keyed_nested = keyed_nested_sibling_of(next_edge);
    if !next_edge.target.edges.is_empty() {
        let child_frame = enter_shape(
            &mut next_edge.target,
            child_enclosing,
            next_edge.seal,
            child_keyed_nested,
            &mut state.owner_set,
            &mut state.undo_slots,
        );
        stack.push(child_frame);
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
    let mut state = KeyInferState {
        conditions,
        multi_valued_fields,
        names,
        owner_set: FxHashSet::default(),
        restricted_owners: FxHashSet::default(),
        undo_slots: Vec::new(),
    };
    let mut stack = vec![enter_shape(
        shape,
        enclosing,
        Seal::Exists,
        KeyedNestedSibling::Absent,
        &mut state.owner_set,
        &mut state.undo_slots,
    )];
    while let Some(top) = stack.last_mut() {
        apply_pending_post(top, &mut state.owner_set, &mut state.undo_slots);
        match top.phase {
            FramePhase::Direct => step_direct_phase(&mut stack, &mut state),
            FramePhase::Sibling => step_sibling_phase(&mut stack, &mut state),
        }
    }
}
