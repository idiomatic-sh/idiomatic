//! Data structures and state representations for acyclic edge-key inference and cacheability analysis.

use crate::pattern_plan::types::{
    EdgeKey, MatchCondition, MatchProperty, MatchValue, Navigation, Seal, StructuralEdge,
    StructuralMatch,
};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_relations::description::types::{FieldMultiplicity, MultiValuedFields, WordText};
use ryo_relations::table::types::Count;
use std::collections::{BTreeSet, VecDeque};
use std::slice::IterMut;

/// Dense preorder shape identifier inside `PatternTreeSummary`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(in crate::pattern_plan) struct ShapeId(pub(in crate::pattern_plan) usize);

/// Dense preorder keyable-edge identifier inside `CacheScanGraph`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(in crate::pattern_plan) struct EdgeNodeId(pub(in crate::pattern_plan) usize);

/// Count of enclosing non-binding (`Absent` / `Count(0)`) edges above a shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pattern_plan) struct NonBindDepth(pub(in crate::pattern_plan) u32);

/// Intrusive linked-list pointer into a flat node slab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pattern_plan) enum SlabLink {
    /// End of linked list.
    Empty,
    /// Index of the next node in the slab.
    Node(Count),
}

/// Optional enclosing keyable-edge node identifier while building `CacheScanGraph`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pattern_plan) enum KeyableEdgeLink {
    /// Top-level synthetic root (outside any keyable edge).
    Root,
    /// Active enclosing keyable edge node.
    Edge(EdgeNodeId),
}

/// Optional parent edge target slot while building `PatternTreeSummary`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pattern_plan) enum ParentEdgeSlot {
    /// Root shape has no parent edge slot.
    Root,
    /// Flat index inside `PatternTreeSummary::edge_targets`.
    Slot(Count),
}

/// Whether a shape or its non-`Absent` descendants bind a given capture slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pattern_plan) enum SlotPresence {
    /// Slot is bound inside the shape.
    Bound,
    /// Slot is not bound inside the shape.
    Absent,
}

/// Whether every enclosing edge down to a subtree has `Seal::Exists`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pattern_plan) enum EnclosingSeal {
    /// Every ancestor edge is `Seal::Exists`; pushing `where` equality into `EdgeKey` is sound.
    ExistsOnly,
    /// At least one ancestor edge is bounded (`First`, `Last`, `MoreThan`, `Count`, `Absent`).
    Bounded,
}

/// Whether a quantifier seal can export capture bindings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pattern_plan) enum SealBinding {
    /// Seal binds slots inside its target.
    Binds,
    /// Seal is negated (`Absent` or `Count(0)`) and exports no bindings.
    NonBinding,
}

/// Whether a `KeyedNested` descendant target can build an outer-invariant cached hash index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pattern_plan) enum TargetCacheability {
    /// No outer-slot or transitively skipped-producer dependency inside a bounded quantifier.
    Cacheable,
    /// Bounded quantifier depends on an outer or transitively skipped slot; cannot cache across owners.
    Uncacheable,
}

/// Whether a shape's own capture is the direct root target of an `EdgeKey::Equal`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pattern_plan) enum RootKeyTarget {
    /// Sibling slot is `target`'s own whole root capture (`KeyedRoot`).
    Root,
    /// Sibling slot is nested inside `target` or uses a regex capture group (`KeyedNested`).
    Nested,
}

/// Binary presence flag used inside pure key-analysis helpers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pattern_plan) enum SeenRef {
    /// Condition not yet observed.
    No,
    /// Condition observed.
    Yes,
}

/// Capture slot bound directly on a `StructuralMatch` node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pattern_plan) enum ShapeSlot {
    /// Shape does not bind a capture slot.
    None,
    /// Shape binds this capture slot ordinal.
    Slot(Count),
}

/// Summary of `KeyedNested` cacheability across a descendant target.
pub(in crate::pattern_plan) struct TargetCacheSummary {
    /// Whether bounded quantifiers in `target` are free of outer/skipped-producer dependencies.
    pub(in crate::pattern_plan) bounded_ok: TargetCacheability,
    /// Slots bound inside `Count` or `MoreThan` cardinality sub-edges (unsafe as `KeyedNested` siblings).
    pub(in crate::pattern_plan) cardinality_slots: FxHashSet<Count>,
    /// Number of shapes visited while building the cache scan graph.
    pub(in crate::pattern_plan) visits: Count,
}

/// Contiguous slice range inside a flat CSR buffer.
#[derive(Clone, Copy)]
pub(in crate::pattern_plan) struct SliceSpan {
    /// Start index into the CSR data buffer.
    pub(in crate::pattern_plan) start: Count,
    /// Number of entries in this slice.
    pub(in crate::pattern_plan) len: Count,
}

/// Intrusive linked-slab node recording one `(producer -> edge_node)` equality dependency.
#[derive(Clone, Copy)]
pub(in crate::pattern_plan) struct RefNode {
    /// Keyable edge node ID whose subtree references the producer slot.
    pub(in crate::pattern_plan) edge_node: EdgeNodeId,
    /// Next node index in `CacheScanGraph::producer_ref_nodes`.
    pub(in crate::pattern_plan) next: SlabLink,
}

/// One node in the linear-size tree of `Unbounded` keyable inner edges inside `target`.
pub(in crate::pattern_plan) struct KeyableEdgeNode {
    /// Nearest enclosing `Unbounded` keyable edge (`EdgeNodeId(0)` for top-level keyable edges).
    pub(in crate::pattern_plan) parent: EdgeNodeId,
    /// Exclusive end of this edge's keyable-edge preorder interval `[id, tout)`.
    pub(in crate::pattern_plan) tout: EdgeNodeId,
    /// Direct child `Unbounded` keyable edges nested inside this edge.
    pub(in crate::pattern_plan) children: Vec<EdgeNodeId>,
    /// Capture slots bound directly inside this edge (not inside any child keyable edge).
    pub(in crate::pattern_plan) direct_bound_slots: Vec<Count>,
}

/// Single-pass O(M) graph of slots, bounded references, and keyable inner edges within a target.
pub(in crate::pattern_plan) struct CacheScanGraph {
    /// All positively bound slots inside `target`.
    pub(in crate::pattern_plan) inner_slots: FxHashSet<Count>,
    /// Slots bound under a bounded quantifier (`First`, `Last`, `Count`, `MoreThan`).
    pub(in crate::pattern_plan) bounded_slots: FxHashSet<Count>,
    /// Slots bound under a cardinality quantifier (`Count`, `MoreThan`).
    pub(in crate::pattern_plan) cardinality_slots: FxHashSet<Count>,
    /// All slots referenced by joins or edge keys inside any bounded quantifier scope.
    pub(in crate::pattern_plan) bounded_refs: Vec<Count>,
    /// Preorder tree of `Unbounded` keyable edges (`edges[0]` is the synthetic root).
    pub(in crate::pattern_plan) edges: Vec<KeyableEdgeNode>,
    /// Flat CSR range metadata for keyable edge nodes directly binding each inner slot.
    pub(in crate::pattern_plan) slot_bind_ranges: FxHashMap<Count, SliceSpan>,
    /// Flat CSR array of ascending preorder keyable edge node IDs.
    pub(in crate::pattern_plan) slot_bind_data: Vec<EdgeNodeId>,
    /// Flat intrusive linked-list head index into `producer_ref_nodes` per producer slot.
    pub(in crate::pattern_plan) producer_ref_heads: FxHashMap<Count, SlabLink>,
    /// Contiguous intrusive-list slab of `(edge_node, next)` producer references.
    pub(in crate::pattern_plan) producer_ref_nodes: Vec<RefNode>,
    /// Deterministic insertion order of distinct producer slots in `producer_ref_heads`.
    pub(in crate::pattern_plan) producer_order: Vec<Count>,
}

/// Per-shape precomputed bottom-up facts indexed by dense preorder `ShapeId`.
#[derive(Clone, Copy)]
pub(in crate::pattern_plan) struct ShapeSummary {
    /// Exclusive end of this shape's preorder subtree range `[id, tout)`.
    pub(in crate::pattern_plan) tout: ShapeId,
    /// Number of enclosing `NonBinding` (`Absent` / `Count(0)`) edges above this shape.
    pub(in crate::pattern_plan) non_binding_depth: NonBindDepth,
    /// Starting offset of this shape's child edge targets in `PatternTreeSummary::edge_targets`.
    pub(in crate::pattern_plan) edge_start: Count,
    /// Inclusive start offset of this subtree's bindings in `PatternTreeSummary::preorder_bindings`.
    pub(in crate::pattern_plan) bind_start: Count,
    /// Exclusive end offset of this subtree's bindings in `PatternTreeSummary::preorder_bindings`.
    pub(in crate::pattern_plan) bind_end: Count,
    /// Raised when `shape` or any binding descendant binds a user slot (`Project` or `Operand`).
    pub(in crate::pattern_plan) has_user_bound: SeenRef,
    /// Raised when `shape` or any `Seal::Exists` descendant has an indexable inline equality join.
    pub(in crate::pattern_plan) has_inline_eq_join: SeenRef,
    /// Raised when any binding edge in `shape`'s subtree has a bounded quantifier seal.
    pub(in crate::pattern_plan) has_bounded_quantifier: SeenRef,
    /// Direct user slot (`Project` or `Operand`) bound on this shape itself.
    pub(in crate::pattern_plan) direct_user_slot: ShapeSlot,
}

/// Sorted binding entry stored in `PatternTreeSummary::slot_entries`.
#[derive(Clone, Copy)]
pub(in crate::pattern_plan) struct ShapeBindingEntry {
    /// Preorder shape identifier where the slot is bound.
    pub(in crate::pattern_plan) shape_id: ShapeId,
    /// Enclosing non-binding depth at `shape_id`.
    pub(in crate::pattern_plan) non_binding_depth: NonBindDepth,
}

/// Raw binding record collected before sorting into `PatternTreeSummary::slot_entries`.
#[derive(Clone, Copy)]
pub(in crate::pattern_plan) struct RawSlotBinding {
    /// Capture slot ordinal.
    pub(in crate::pattern_plan) slot: Count,
    /// Preorder shape identifier where `slot` is bound.
    pub(in crate::pattern_plan) shape_id: ShapeId,
    /// Enclosing non-binding depth at `shape_id`.
    pub(in crate::pattern_plan) non_binding_depth: NonBindDepth,
}

/// Precomputed single-pass O(S) summary of a `StructuralMatch` tree using flat CSR slot storage.
pub(in crate::pattern_plan) struct PatternTreeSummary {
    /// Per-shape summary indexed by dense preorder `ShapeId`.
    pub(in crate::pattern_plan) shapes: Vec<ShapeSummary>,
    /// Flat array of child target `ShapeId`s indexed by `shapes[id].edge_start + edge_idx`.
    pub(in crate::pattern_plan) edge_targets: Vec<ShapeId>,
    /// Flat CSR range metadata for each capture slot's sorted binding occurrences.
    pub(in crate::pattern_plan) slot_ranges: FxHashMap<Count, SliceSpan>,
    /// Flat array of binding entries sorted by `shape_id` per slot range.
    pub(in crate::pattern_plan) slot_entries: Vec<ShapeBindingEntry>,
    /// All slot bindings in exact DFS preorder, sliced per shape by `[bind_start..bind_end)`.
    pub(in crate::pattern_plan) preorder_bindings: Vec<RawSlotBinding>,
}

/// Pre-indexed equality candidate `Read(left_slot, prop) == Read(right_slot, prop)` from clause conditions.
#[derive(Clone, Copy)]
pub(in crate::pattern_plan) struct EqKeyCandidate {
    /// Original condition ordinal preserving deterministic priority order.
    pub(in crate::pattern_plan) cond_idx: Count,
    /// Left-hand capture slot.
    pub(in crate::pattern_plan) left_slot: Count,
    /// Right-hand capture slot.
    pub(in crate::pattern_plan) right_slot: Count,
    /// Shared indexable scalar property.
    pub(in crate::pattern_plan) property: MatchProperty,
}

/// Pre-indexed per-clause condition metadata eliminating Θ(N²) condition rescans in edge-key inference.
pub(in crate::pattern_plan) struct ConditionKeyIndex {
    /// Indexable equality candidates in ascending original condition order.
    pub(in crate::pattern_plan) candidates: Vec<EqKeyCandidate>,
    /// Flat CSR range metadata mapping each capture slot to its incident candidate indices.
    pub(in crate::pattern_plan) slot_cand_ranges: FxHashMap<Count, SliceSpan>,
    /// Flat CSR array of candidate indices sorted ascending per slot.
    pub(in crate::pattern_plan) slot_cand_indices: Vec<Count>,
    /// Set of capture slots whose `MatchProperty::FieldIndex` is read anywhere in clause conditions.
    pub(in crate::pattern_plan) field_index_slots: FxHashSet<Count>,
    /// Deterministic list of capture slots reading `MatchProperty::FieldIndex`.
    pub(in crate::pattern_plan) field_index_slots_list: Vec<Count>,
}

/// Borrowed lookup bundle passed to `infer_edge_key` to keep parameter count compact.
#[derive(Clone, Copy)]
pub(in crate::pattern_plan) struct KeyLookupRef<'a> {
    /// Precomputed single-pass pattern tree summary.
    pub(in crate::pattern_plan) summary: &'a PatternTreeSummary,
    /// Pre-indexed per-clause equality candidates and `FieldIndex` slot sets.
    pub(in crate::pattern_plan) cond_index: &'a ConditionKeyIndex,
}

/// Best nested equality candidate discovered so far (ordered by earliest original condition ordinal).
#[derive(Clone, Copy)]
pub(in crate::pattern_plan) enum BestKeyCandidate {
    /// No nested candidate found yet.
    None,
    /// Earliest matching candidate by `cond_idx`.
    Found {
        /// Original clause condition index.
        cond_idx: Count,
        /// Lowered equality edge key.
        key: EdgeKey,
    },
}

/// Closed lookup result for a shape's outgoing edge target `ShapeId`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pattern_plan) enum EdgeTargetId {
    /// Edge index or shape identifier was out of bounds.
    Absent,
    /// Dense preorder `ShapeId` of the child edge target.
    At(ShapeId),
}

/// Taint status of one keyable edge during BFS unavailability closure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pattern_plan) enum TaintFlag {
    /// Edge is not yet tainted.
    Untainted,
    /// Edge is tainted by an unavailable producer slot.
    Tainted,
}

/// Path-compressing DSU + taint queue jumping over already-tainted keyable edges in O(alpha(M)).
pub(in crate::pattern_plan) struct TaintDsu {
    /// DSU parent pointer pointing toward the nearest untainted ancestor keyable edge.
    pub(in crate::pattern_plan) parent: Vec<EdgeNodeId>,
    /// Per-edge taint flag.
    pub(in crate::pattern_plan) tainted: Vec<TaintFlag>,
    /// FIFO queue of newly tainted keyable edges awaiting descendant/slot propagation.
    pub(in crate::pattern_plan) edge_queue: VecDeque<EdgeNodeId>,
}

/// Whether an intermediate path inside a keyed descendant edge can fan out across multiple nodes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::pattern_plan) enum PathFanout {
    /// Every edge along the path visits at most one candidate.
    Single,
    /// At least one edge along the path may visit multiple candidates.
    Multiple,
}

/// Result of searching a single shape's inline `StructuralTest::Join` list for an indexable equality.
pub(in crate::pattern_plan) enum InlineJoinFound {
    /// No eligible inline equality join was found on this shape.
    Absent,
    /// Found an eligible inline equality join at `test_idx`.
    Found {
        /// Index of the promoted `StructuralTest::Join` inside `shape.tests`.
        test_idx: Count,
        /// Already-bound enclosing or prior-sibling owner slot.
        owner: Count,
        /// Shared indexable property.
        property: MatchProperty,
    },
}

/// Operation counts returned by key inference for O(D) scaling proofs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pattern_plan) struct KeyInferMetrics {
    /// Total shape visits performed across key inference and cacheability analysis.
    pub(in crate::pattern_plan) shape_visits: Count,
    /// Total frame inspections performed across watermark, restriction, and post-updates.
    pub(in crate::pattern_plan) frame_inspections: Count,
}

/// Co-mutated shape root and slot-name table passed to key inference.
pub(in crate::pattern_plan) struct KeyInferTarget<'a> {
    /// Root structural match tree whose edges receive inferred keys.
    pub(in crate::pattern_plan) shape: &'a mut StructuralMatch,
    /// Mutable dense capture slot table for allocating synthetic `KeyOnly` slots.
    pub(in crate::pattern_plan) names: &'a mut Vec<WordText>,
}

/// Traversal scope while scanning a `KeyedNested` descendant target for outer-slot dependencies.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::pattern_plan) enum QuantifierScope {
    /// Strictly outside bounded quantifiers (`Exists` only); exports slots and skips non-binding probes.
    Unbounded,
    /// Inside a binding `First` or `Last` bounded quantifier; exports bounded slots, forbids outer deps.
    BoundedPosition,
    /// Inside a binding `Count` or `MoreThan` cardinality quantifier; exports bounded and cardinality slots.
    BoundedCardinality,
    /// Inside a non-binding probe (`Absent` or `Count(0)`) nested under a bounded quantifier.
    BoundedNonBinding,
}

/// Current open slot run while building CSR ranges in a single linear pass.
#[derive(Clone, Copy)]
pub(in crate::pattern_plan) enum ActiveBindRun {
    /// No entries processed yet.
    Empty,
    /// Active run for `slot` starting at `start`.
    Run {
        /// Inner capture slot being grouped.
        slot: Count,
        /// Start offset inside the sorted buffer.
        start: Count,
    },
}

/// Explicit DFS work item for one-pass O(M) `CacheScanGraph` construction.
pub(in crate::pattern_plan) enum ScanAction<'a> {
    /// Visit `shape` under `scope` and nearest enclosing keyable edge `edge_node`.
    EnterShape {
        /// Shape node being visited.
        shape: &'a StructuralMatch,
        /// Active quantifier scope.
        scope: QuantifierScope,
        /// Nearest enclosing `Unbounded` keyable edge.
        edge_node: KeyableEdgeLink,
    },
    /// Enter one `Unbounded` keyable edge, allocating its preorder node ID and pushing `LeaveKeyableEdge`.
    EnterKeyableEdge {
        /// Enclosing keyable edge node ID (`EdgeNodeId(0)` if top-level).
        parent_edge: EdgeNodeId,
        /// Keyable edge being entered.
        edge: &'a StructuralEdge,
    },
    /// Close `edge_node`'s Euler-tour interval after all nested keyable edges have been assigned.
    LeaveKeyableEdge {
        /// Keyable edge node ID being closed.
        edge_node: EdgeNodeId,
    },
}

/// One `(slot, edge_node)` raw binding pair collected while building `CacheScanGraph`.
#[derive(Clone, Copy)]
pub(in crate::pattern_plan) struct SlotEdgeBind {
    /// Capture slot bound inside `edge_node`.
    pub(in crate::pattern_plan) slot: Count,
    /// Keyable edge node ID directly binding `slot`.
    pub(in crate::pattern_plan) edge_node: EdgeNodeId,
}

/// Co-mutated builder state accumulating `CacheScanGraph` in one DFS pass.
pub(in crate::pattern_plan) struct GraphBuildState<'a> {
    /// Partially built graph.
    pub(in crate::pattern_plan) graph: CacheScanGraph,
    /// Raw slot bindings collected in ascending preorder `edge_node` order.
    pub(in crate::pattern_plan) raw_slot_binds: Vec<SlotEdgeBind>,
    /// Explicit DFS stack.
    pub(in crate::pattern_plan) stack: Vec<ScanAction<'a>>,
}

/// Single-pass O(M) `CacheScanGraph` paired with shape visit count.
pub(in crate::pattern_plan) struct BuiltCacheScanGraph {
    /// Constructed scan graph.
    pub(in crate::pattern_plan) graph: CacheScanGraph,
    /// Total shapes visited during construction.
    pub(in crate::pattern_plan) visits: Count,
}

/// Reusable scratch buffers collecting every capture slot referenced inside a `MatchCondition`.
pub(in crate::pattern_plan) struct CondSlotScratch<'a> {
    /// Traversal stack of `MatchValue` references.
    pub(in crate::pattern_plan) vals: Vec<&'a MatchValue>,
    /// Collected capture slots for the active condition.
    pub(in crate::pattern_plan) slots: Vec<Count>,
}

/// Unified work item flattening slot propagation, DSU climbs, and edge draining into one loop.
pub(in crate::pattern_plan) enum TaintWork {
    /// Propagate all equality references to unavailable `Count`.
    Slot(Count),
    /// Visit producer ref-list node `ref_idx` for `slot`.
    RefNode {
        /// Unavailable producer slot.
        slot: Count,
        /// Current intrusive list index into `producer_ref_nodes`.
        ref_idx: Count,
    },
    /// Climb one untainted ancestor keyable edge for `slot`.
    Climb {
        /// Unavailable producer slot.
        slot: Count,
        /// Current candidate keyable edge node.
        edge_node: EdgeNodeId,
    },
}

/// Explicit DFS frame used during iterative O(S) `PatternTreeSummary` construction.
pub(in crate::pattern_plan) enum SummaryStep<'a> {
    /// Enter `shape` for the first time, assigning its preorder `ShapeId`.
    Enter {
        /// Borrowed shape node being entered.
        shape: &'a StructuralMatch,
        /// Parent shape's flat slot inside `edge_targets`.
        parent_edge_slot: ParentEdgeSlot,
        /// Number of enclosing `NonBinding` edges above `shape`.
        non_binding_depth: NonBindDepth,
    },
    /// Leave `shape_id` after all child shapes have been summarized.
    Leave {
        /// Preorder identifier of the completing shape.
        shape_id: ShapeId,
        /// Borrowed edge list of `shape_id` for bottom-up aggregation.
        edges: &'a [StructuralEdge],
    },
}

/// Shared mutable state threaded through iterative edge-key inference traversal.
pub(in crate::pattern_plan) struct KeyInferState<'a> {
    /// Clause-level `where` conditions.
    pub(in crate::pattern_plan) conditions: &'a [MatchCondition],
    /// Pre-indexed equality candidates and `FieldIndex` slots built once per clause.
    pub(in crate::pattern_plan) cond_index: ConditionKeyIndex,
    /// Provider multi-valued field contract.
    pub(in crate::pattern_plan) multi_valued_fields: MultiValuedFields,
    /// Mutable slot-name table for allocating synthetic `KeyOnly` slots.
    pub(in crate::pattern_plan) names: &'a mut Vec<WordText>,
    /// Precomputed single-pass O(S) bottom-up tree summary.
    pub(in crate::pattern_plan) summary: PatternTreeSummary,
    /// Currently visible owner slots.
    pub(in crate::pattern_plan) owner_set: FxHashSet<Count>,
    /// Position of each visible owner slot in `undo_slots` for O(1) outer-slot checks.
    pub(in crate::pattern_plan) owner_slot_pos: FxHashMap<Count, Count>,
    /// Reusable scratch set for restricted inner-only owner views inside `KeyedNested` scopes.
    pub(in crate::pattern_plan) restricted_owners: FxHashSet<Count>,
    /// Reusable scratch set materializing one `Navigation`'s prior positive sibling slots.
    pub(in crate::pattern_plan) sibling_scratch: FxHashSet<Count>,
    /// Chronological undo trail of slots inserted into `owner_set`.
    pub(in crate::pattern_plan) undo_slots: Vec<Count>,
    /// Total shape visits performed across key inference and cacheability analysis.
    pub(in crate::pattern_plan) shape_visits: Count,
    /// Total enclosing-frame inspections performed across watermark/restriction/post-update steps.
    pub(in crate::pattern_plan) frame_inspections: Count,
}

/// Cohesive context binding key-inference state and one descendant edge under inspection.
pub(in crate::pattern_plan) struct DescendantKeyCtx<'a, 'b> {
    /// Shared mutable key-inference state.
    pub(in crate::pattern_plan) state: &'a mut KeyInferState<'b>,
    /// Candidate node-only `Navigation::Descendant` edge.
    pub(in crate::pattern_plan) edge: &'a mut StructuralEdge,
}

/// Co-mutated state and target shape for allocating a synthetic key-only slot.
pub(in crate::pattern_plan) struct InlineSlotAllocCtx<'a, 'b> {
    /// Shared mutable key-inference state.
    pub(in crate::pattern_plan) state: &'a mut KeyInferState<'b>,
    /// Target shape receiving any synthetic `KeyOnly` capture slot.
    pub(in crate::pattern_plan) shape: &'a mut StructuralMatch,
}

/// Whether a descendant edge target already exports user captures before key inference.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::pattern_plan) enum TargetExportState {
    /// Target has no user-bound captures; it lowers as a short-circuiting probe.
    ProbeOnly,
    /// Target exports at least one user-bound capture.
    Exporting,
}

/// Result of locating a nested inline `StructuralTest::Join` to promote onto a descendant edge.
pub(in crate::pattern_plan) enum PromotedInlineJoin<'a> {
    /// No promotable nested inline equality join was found.
    Absent,
    /// Found a promotable join on `shape` at `test_idx`.
    Found {
        /// Preorder summary identifier of `shape`.
        shape_id: ShapeId,
        /// Shape owning the promoted inline join.
        shape: &'a mut StructuralMatch,
        /// Index of the promoted join inside `shape.tests`.
        test_idx: Count,
        /// Already-bound owner slot.
        owner: Count,
        /// Shared indexable property.
        property: MatchProperty,
    },
}

/// Stack entry for iterative nested inline-join search.
pub(in crate::pattern_plan) struct NestedJoinWork<'a> {
    /// Preorder summary identifier of `shape`.
    pub(in crate::pattern_plan) cur_id: ShapeId,
    /// Mutable nested shape being inspected.
    pub(in crate::pattern_plan) shape: &'a mut StructuralMatch,
    /// Cumulative path fanout from descendant target root to `shape`.
    pub(in crate::pattern_plan) fanout: PathFanout,
}

/// Iterative DFS outcome locating a promotable nested inline join along `Seal::Exists` edges.
pub(in crate::pattern_plan) struct NestedJoinSearch<'a> {
    /// Promoted join if found.
    pub(in crate::pattern_plan) found: PromotedInlineJoin<'a>,
    /// Total nested shapes visited during search.
    pub(in crate::pattern_plan) visits: Count,
}

/// Optional cached cacheability verdict computed during descendant key inference.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::pattern_plan) enum CachedVerdict {
    /// Not yet evaluated for this descendant target.
    Unevaluated,
    /// Already evaluated with this verdict.
    Evaluated(TargetCacheability),
}

/// Flat linked-slab node storing one prior positive sibling slot for a `Navigation` key.
#[derive(Clone, Copy)]
pub(in crate::pattern_plan) struct SiblingSlotNode {
    /// Positive slot bound under the prior sibling edge.
    pub(in crate::pattern_plan) slot: Count,
    /// Next node index in `KeyFrame::sibling_field_nodes`.
    pub(in crate::pattern_plan) next: SlabLink,
}

/// Active traversal phase within one `StructuralMatch` frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pattern_plan) enum FramePhase {
    /// Processing non-`After`/`Before` edges and deferring sibling edges.
    Direct,
    /// Processing deferred `After`/`Before` edges against all direct-edge slots.
    Sibling,
}

/// Whether a `StructuralMatch` frame is the root target of an enclosing `KeyedNested` edge.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::pattern_plan) enum KeyedNestedScope {
    /// Frame is not the target of an enclosing `KeyedNested` edge.
    None,
    /// Frame is the target of an enclosing `KeyedNested` edge keying on `sibling`.
    Active {
        /// Nested capture slot keyed by the enclosing `KeyedNested` edge.
        sibling: Count,
        /// Undo-log watermark at entry to this target before binding its own slots.
        outer_watermark: Count,
    },
}

/// Optional nested sibling slot carried by a `KeyedNested` edge into its child frame.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::pattern_plan) enum KeyedNestedSibling {
    /// Edge is unkeyed or `KeyedRoot`.
    Absent,
    /// Edge is `KeyedNested` keying on `Count`.
    Slot(Count),
}

/// Post-child slot registration applied after returning from a binding child edge.
pub(in crate::pattern_plan) enum PendingPost {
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
pub(in crate::pattern_plan) enum BoundedFrameIdx {
    /// No frame in `0..=self_idx` was entered via a non-`Exists` seal.
    None,
    /// Highest frame index in `0..=self_idx` with `entry_seal != Seal::Exists`.
    At(Count),
}

/// Deferred sibling edge waiting for the `Sibling` pass of its parent `KeyFrame`.
pub(in crate::pattern_plan) struct DeferredSiblingEdge<'a> {
    /// Preorder summary identifier of `edge.target`.
    pub(in crate::pattern_plan) target_id: ShapeId,
    /// Mutable deferred `After` / `Before` edge.
    pub(in crate::pattern_plan) edge: &'a mut StructuralEdge,
}

/// Explicit stack frame for iterative acyclic `EdgeKey` inference.
pub(in crate::pattern_plan) struct KeyFrame<'a> {
    /// Preorder summary identifier of this shape.
    pub(in crate::pattern_plan) shape_id: ShapeId,
    /// Index of the next edge to be yielded by `remaining`.
    pub(in crate::pattern_plan) edge_cursor: Count,
    /// Enclosing seal context for this shape.
    pub(in crate::pattern_plan) enclosing: EnclosingSeal,
    /// Enclosing `KeyedNested` scope if this frame is the target of a `KeyedNested` edge.
    pub(in crate::pattern_plan) keyed_nested: KeyedNestedScope,
    /// Maximum `outer_watermark` of any active `KeyedNested` frame in `0..=self_idx`.
    pub(in crate::pattern_plan) top_keyed_watermark: Count,
    /// Maximum `outer_watermark` of any active `KeyedNested` frame strictly below a non-`Exists` frame.
    pub(in crate::pattern_plan) strict_bounded_keyed_watermark: Count,
    /// Highest stack index in `0..=self_idx` entered via a non-`Exists` seal.
    pub(in crate::pattern_plan) nearest_bounded_idx: BoundedFrameIdx,
    /// Undo log watermark to unwind `owner_set` when this frame exits.
    pub(in crate::pattern_plan) watermark: Count,
    /// Current pass phase over `edges`.
    pub(in crate::pattern_plan) phase: FramePhase,
    /// Remaining unvisited edges during the `Direct` pass.
    pub(in crate::pattern_plan) remaining: IterMut<'a, StructuralEdge>,
    /// Deferred sibling edges processed in reverse pop order during `Sibling`.
    pub(in crate::pattern_plan) deferred: Vec<DeferredSiblingEdge<'a>>,
    /// Intrusive linked-list head into `sibling_field_nodes` per `Navigation`.
    pub(in crate::pattern_plan) sibling_field_heads: FxHashMap<Navigation, SlabLink>,
    /// Flat slab of prior positive sibling slots across all `Navigation` buckets.
    pub(in crate::pattern_plan) sibling_field_nodes: Vec<SiblingSlotNode>,
    /// Prior positive slots bound under any multi-valued field edge.
    pub(in crate::pattern_plan) multi_field_slots: FxHashSet<Count>,
    /// Slots bound by inner edges keyed on an outer/skipped slot relative to this `KeyedNested` frame.
    pub(in crate::pattern_plan) skipped_slots: BTreeSet<Count>,
    /// User-visible capture slots accumulated bottom-up across this shape's binding subtree.
    pub(in crate::pattern_plan) collected_bound: Vec<Count>,
    /// Deferred slot recording to apply once the active child edge completes.
    pub(in crate::pattern_plan) pending_post: PendingPost,
}

/// Cohesive iterative stack engine driving acyclic `EdgeKey::Equal` inference.
pub(in crate::pattern_plan) struct KeyInferEngine<'a, 'b> {
    /// Shared traversal state and precomputed tree summary.
    pub(in crate::pattern_plan) state: KeyInferState<'b>,
    /// Active DFS frame stack.
    pub(in crate::pattern_plan) stack: Vec<KeyFrame<'a>>,
    /// Stack indices of enclosing frames carrying `KeyedNestedScope::Active`.
    pub(in crate::pattern_plan) active_keyed_frames: Vec<Count>,
}

/// Co-mutated engine and shape target for pushing a new frame onto `engine.stack`.
pub(in crate::pattern_plan) struct PushFrameCtx<'a, 'b, 'c> {
    /// Active key-inference engine.
    pub(in crate::pattern_plan) engine: &'c mut KeyInferEngine<'a, 'b>,
    /// Non-leaf shape node being entered.
    pub(in crate::pattern_plan) shape: &'a mut StructuralMatch,
}

/// Co-mutated engine and direct-phase edge under key inference.
pub(in crate::pattern_plan) struct DirectEdgeCtx<'a, 'b, 'c> {
    /// Active key-inference engine.
    pub(in crate::pattern_plan) engine: &'c mut KeyInferEngine<'a, 'b>,
    /// Candidate non-sibling edge.
    pub(in crate::pattern_plan) edge: &'c mut StructuralEdge,
}

/// Closed selector for the active owner slot set during inline-join key inference.
#[derive(Clone, Copy)]
pub(in crate::pattern_plan) enum InlineOwnerScope<'a> {
    /// All visible owner slots in `state.owner_set`.
    AllOwners,
    /// Inner-only owner slots in `state.restricted_owners`.
    Restricted,
    /// Prior sibling-field owner slots materialized in `state.sibling_scratch`.
    SiblingScratch,
    /// Prior multi-valued field owner slots borrowed from the parent frame.
    Borrowed(&'a FxHashSet<Count>),
}
