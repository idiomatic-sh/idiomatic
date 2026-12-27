//! Acyclic `EdgeKey::Equal` inference for sibling, multi-valued field, and descendant edges.

mod cacheable;
mod descendant;
mod engine;
mod summary;

#[cfg(test)]
use self::cacheable::analyze_nested_desc_cacheability;
use self::cacheable::{SeenRef, ShapeSlot};
use self::engine::KeyInferEngine;
use self::summary::PatternTreeSummary;
use super::super::schema::EnclosingSeal;
use super::super::types::{MatchCondition, Navigation, Seal, StructuralEdge, StructuralMatch};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_relations::description::types::{FieldMultiplicity, MultiValuedFields};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::collections::BTreeSet;
use std::slice::IterMut;

/// Sentinel index marking the end of a per-navigation sibling slot chain inside `KeyFrame`.
const SIBLING_NONE: usize = usize::MAX;

/// Flat linked-slab node storing one prior positive sibling slot for a `Navigation` key.
#[derive(Clone, Copy)]
struct SiblingSlotNode {
    /// Positive slot bound under the prior sibling edge.
    slot: Count,
    /// Next node index in `KeyFrame::sibling_field_nodes`, or `SIBLING_NONE`.
    next: usize,
}

/// Active traversal phase within one `StructuralMatch` frame.
#[derive(Clone, Copy, PartialEq, Eq)]
enum FramePhase {
    /// Processing non-`After`/`Before` edges and deferring sibling edges.
    Direct,
    /// Processing deferred `After`/`Before` edges against all direct-edge slots.
    Sibling,
}

/// Whether a `StructuralMatch` frame is the root target of an enclosing `KeyedNested` edge.
#[derive(Clone, Copy, PartialEq, Eq)]
enum KeyedNestedScope {
    /// Frame is not the target of an enclosing `KeyedNested` edge.
    None,
    /// Frame is the target of an enclosing `KeyedNested` edge keying on `sibling`.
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

/// Post-child slot registration applied after returning from a binding child edge.
enum PendingPost {
    /// No pending post-child update.
    None,
    /// Register bound slots from a completed direct or sibling edge.
    Record {
        /// Navigation axis of the completed edge.
        navigation: Navigation,
        /// Quantifier seal of the completed edge.
        seal: Seal,
        /// Multiplicity of the completed field navigation, if applicable.
        multiplicity: FieldMultiplicity,
        /// Whether this edge was processed in the `Direct` phase (updates `owner_set`/field maps).
        from_direct: SeenRef,
        /// Inferred `EdgeKey::Equal` owner slot if this edge became keyed.
        key_owner: ShapeSlot,
        /// Binding-seal user capture slots bound inside the edge target (filled on leaf or pop).
        bound: Vec<Count>,
    },
}

/// Nearest enclosing stack index (inclusive) entered via a non-`Exists` quantifier seal.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BoundedFrameIdx {
    /// No frame in `0..=self_idx` was entered via a non-`Exists` seal.
    None,
    /// Highest frame index in `0..=self_idx` with `entry_seal != Seal::Exists`.
    At(usize),
}

/// Explicit stack frame for iterative acyclic `EdgeKey` inference.
struct KeyFrame<'a> {
    /// Preorder summary identifier of this shape.
    shape_id: usize,
    /// Index of the next edge to be yielded by `remaining`.
    edge_cursor: usize,
    /// Enclosing seal context for this shape.
    enclosing: EnclosingSeal,
    /// Enclosing `KeyedNested` scope if this frame is the target of a `KeyedNested` edge.
    keyed_nested: KeyedNestedScope,
    /// Maximum `outer_watermark` of any active `KeyedNested` frame in `0..=self_idx`.
    top_keyed_watermark: usize,
    /// Maximum `outer_watermark` of any active `KeyedNested` frame strictly below a non-`Exists` frame.
    strict_bounded_keyed_watermark: usize,
    /// Highest stack index in `0..=self_idx` entered via a non-`Exists` seal.
    nearest_bounded_idx: BoundedFrameIdx,
    /// Undo log watermark to unwind `owner_set` when this frame exits.
    watermark: usize,
    /// Current pass phase over `edges`.
    phase: FramePhase,
    /// Remaining unvisited edges during the `Direct` pass.
    remaining: IterMut<'a, StructuralEdge>,
    /// Deferred `(target_shape_id, edge)` pairs processed in reverse pop order during `Sibling`.
    deferred: Vec<(usize, &'a mut StructuralEdge)>,
    /// Intrusive linked-list head into `sibling_field_nodes` per `Navigation`.
    sibling_field_heads: FxHashMap<Navigation, usize>,
    /// Flat slab of prior positive sibling slots across all `Navigation` buckets.
    sibling_field_nodes: Vec<SiblingSlotNode>,
    /// Prior positive slots bound under any multi-valued field edge.
    multi_field_slots: FxHashSet<Count>,
    /// Slots bound by inner edges keyed on an outer/skipped slot relative to this `KeyedNested` frame.
    skipped_slots: BTreeSet<Count>,
    /// User-visible capture slots accumulated bottom-up across this shape's binding subtree.
    collected_bound: Vec<Count>,
    /// Deferred slot recording to apply once the active child edge completes.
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
    /// Precomputed single-pass O(S) bottom-up tree summary.
    summary: PatternTreeSummary,
    /// Currently visible owner slots.
    owner_set: FxHashSet<Count>,
    /// Position of each visible owner slot in `undo_slots` for O(1) outer-slot checks.
    owner_slot_pos: FxHashMap<Count, usize>,
    /// Reusable scratch set for restricted inner-only owner views inside `KeyedNested` scopes.
    restricted_owners: FxHashSet<Count>,
    /// Reusable scratch set materializing one `Navigation`'s prior positive sibling slots.
    sibling_scratch: FxHashSet<Count>,
    /// Chronological undo trail of slots inserted into `owner_set`.
    undo_slots: Vec<Count>,
    /// Total shape visits performed across `infer_edge_keys` and cacheability analysis.
    shape_visits: usize,
    /// Total enclosing-frame inspections performed across watermark/restriction/post-update steps.
    frame_inspections: usize,
}

impl KeyInferState<'_> {
    /// Remove all slots present in `skipped` from `self.restricted_owners`.
    fn remove_skipped_slots(&mut self, skipped: &BTreeSet<Count>) {
        for slot in skipped {
            if self.restricted_owners.remove(slot) {
                // Excluded skipped-producer slot from restricted owner set.
            }
        }
    }
}

/// Co-mutated shape root and slot-name table passed to `infer_edge_keys`.
pub(crate) struct KeyInferTarget<'a> {
    /// Root structural match tree whose edges receive inferred keys.
    pub(crate) shape: &'a mut StructuralMatch,
    /// Mutable dense capture slot table for allocating synthetic `KeyOnly` slots.
    pub(crate) names: &'a mut Vec<WordText>,
}

/// Operation counts returned by `infer_edge_keys_with_metrics` for O(D) scaling proofs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct KeyInferMetrics {
    /// Total shape visits performed across `infer_edge_keys` and cacheability analysis.
    pub(crate) shape_visits: usize,
    /// Total frame inspections performed across `min_allowed_owner_watermark`, restriction, and post-updates.
    pub(crate) frame_inspections: usize,
}

/// Infer `EdgeKey::Equal` strictly acyclically, returning total shape visits and frame inspections.
pub(crate) fn infer_edge_keys_with_metrics(
    target: &mut KeyInferTarget<'_>,
    conditions: &[MatchCondition],
    enclosing: EnclosingSeal,
    multi_valued_fields: MultiValuedFields,
) -> KeyInferMetrics {
    if target.shape.edges.is_empty() {
        return KeyInferMetrics {
            shape_visits: 1_usize,
            frame_inspections: 0_usize,
        };
    }
    let summary = PatternTreeSummary::build(target.shape);
    let mut engine = KeyInferEngine {
        state: KeyInferState {
            conditions,
            multi_valued_fields,
            names: target.names,
            summary,
            owner_set: FxHashSet::default(),
            owner_slot_pos: FxHashMap::default(),
            restricted_owners: FxHashSet::default(),
            sibling_scratch: FxHashSet::default(),
            undo_slots: Vec::with_capacity(8_usize),
            shape_visits: 0,
            frame_inspections: 0,
        },
        stack: Vec::with_capacity(8_usize),
        active_keyed_frames: Vec::new(),
    };
    engine.push_shape_frame(
        0,
        target.shape,
        enclosing,
        Seal::Exists,
        KeyedNestedSibling::Absent,
    );
    while !engine.stack.is_empty() {
        engine.apply_pending_post();
        let Some(phase) = engine.stack.last().map(|top| top.phase) else {
            break;
        };
        match phase {
            FramePhase::Direct => engine.step_direct_phase(),
            FramePhase::Sibling => engine.step_sibling_phase(),
        }
    }
    KeyInferMetrics {
        shape_visits: engine.state.shape_visits,
        frame_inspections: engine.state.frame_inspections,
    }
}

/// Infer `EdgeKey::Equal` strictly acyclically on existential `After`/`Before`, multi-valued field, and `Descendant` edges.
pub(super) fn infer_edge_keys(
    target: &mut KeyInferTarget<'_>,
    conditions: &[MatchCondition],
    enclosing: EnclosingSeal,
    multi_valued_fields: MultiValuedFields,
) {
    let metrics = infer_edge_keys_with_metrics(target, conditions, enclosing, multi_valued_fields);
    debug_assert!(
        metrics.shape_visits >= 1_usize,
        "edge key inference visits at least root"
    );
}

#[cfg(test)]
pub(crate) use cacheable::TargetCacheability as TestTargetCacheability;

#[cfg(test)]
pub(crate) fn analyze_cacheability_visits_for_test(
    target: &StructuralMatch,
    owner_set: &FxHashSet<Count>,
    conditions: &[MatchCondition],
) -> (TestTargetCacheability, usize) {
    let summary = analyze_nested_desc_cacheability(target, owner_set, conditions);
    (summary.bounded_ok, summary.visits)
}
