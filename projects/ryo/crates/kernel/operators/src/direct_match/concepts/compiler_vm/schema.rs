//! Pure data shapes for flat VM emission, static VM analysis, and `DecisionDag` leaf resume plans.

use super::types::{
    AncStepCount, CaptureSlotU16, DenseNodeIdx, GraphEdgeIdx, GraphNodeIdx, NeedleOrigin,
    PlanTableId, SlotLookup, VmOpIdx, VmReg, VmRootStep,
};
use crate::direct_match::concepts::binding_root::schema::BindingRootClause;
use crate::direct_match::concepts::compiler_dag_ir::constants::MAX_IR_NODES;
use crate::direct_match::concepts::compiler_dag_ir::schema::ShapeIr;
use crate::direct_match::concepts::compiler_dag_ir::types::{
    EdgeOrderIdx, FieldNodeMask, IrNodeIdx, OwnerSlotMask,
};
use crate::direct_match::concepts::compiler_shape::types::{
    ByteBox, ClauseU16, ExportCaps, WordList,
};
use crate::direct_match::concepts::compiler_trie::types::{TrailSlot, TrieArenaIdx};
use crate::direct_match::concepts::program_ir::schema::{CompiledEdge, CompiledShape};
use crate::direct_match::concepts::vm_fused::schema::FusedBucket;
use crate::direct_match::concepts::vm_ir::schema::{
    AncScope, AxisExec, ClauseId, CompiledFactTest, CompiledJoinTest, CompiledRegex, DescAncDepth,
    EdgeId, KeyOrigin, KindFilter, RequiredNeedle, SibPosFilter, SlotTarget, TokScope,
};
use crate::direct_match::concepts::vm_ops::schema::{
    DescLowerBound, DescUpperBound, VmOp, VmProgram, VmTupleSetCheck,
};
use crate::direct_match::concepts::vm_trie::schema::{
    DagRegBind, DagResumeSpec, DagSlotBind, DirectPlan, DirectSlotBind, LeafOverride,
};
use crate::direct_match::schema::{CompiledClause, DagCoverageSummary};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{Count, Flag, KindBits};
use ryo_plan::pattern_plan::types::MatchValue;
use std::collections::BTreeSet;

/// Mutable builder accumulating VM instructions and side tables for one clause.
pub(crate) struct VmBuilder {
    /// Emitted VM instructions.
    pub(crate) ops: Vec<VmOp>,
    /// Side table of compiled cross-slot join tests.
    pub(crate) joins: Vec<CompiledJoinTest>,
    /// Side table of required needle groups.
    pub(crate) needles: Vec<Box<[RequiredNeedle]>>,
    /// High-water mark of capture slots used by the VM program.
    pub(crate) max_slots: Count,
    /// Whether the VM must track full ancestor sets.
    pub(crate) track_anc_all: Flag,
    /// Bitmask of slots whose owner context is depended on by downstream tests.
    pub(crate) owner_dep_slots: OwnerSlotMask,
    /// Mask of node-only grammar kinds.
    pub(crate) node_kinds: KindMask,
    /// Capture slots read outside their binding edge (`Empty` for closed guards with zero set allocation).
    pub(crate) live_slots: LiveSlots,
}

/// Capture-slot liveness set threaded into VM emission (`Empty` for closed guards with zero set allocation).
pub(crate) enum LiveSlots {
    /// Closed shape with zero exported captures (allocates no set).
    Empty,
    /// Active set of capture slots read outside their binding edge.
    Active(BTreeSet<Count>),
}

/// Trailing tuple-set check batch passed to VM finalization (`Empty` avoids empty `Vec` construction).
pub(crate) enum TupleCheckBatch {
    /// No trailing tuple-set checks to append.
    Empty,
    /// Owned tuple-set checks appended before terminal `VmOp::Emit`.
    Checks(Vec<VmTupleSetCheck>),
}

/// Compilation inputs shared across the root shape lowering pass.
pub(crate) struct VmCompileConfig {
    /// Whether every axis must track ancestor pointers.
    pub(crate) track_anc_all: Flag,
    /// Bitmask of capture slots whose owner node is referenced by conditions.
    pub(crate) owner_dep_slots: OwnerSlotMask,
    /// Language node-kind mask used to identify node-only targets.
    pub(crate) node_kinds: KindMask,
    /// Capture slots read outside their binding edge.
    pub(crate) live_slots: LiveSlots,
}

/// Context for emitting a single shape into a `VmBuilder`.
#[derive(Clone, Copy)]
pub(crate) struct EmitShapeCtx {
    /// Target register holding the matched node or token.
    pub(crate) reg: VmReg,
    /// Next free VM register index available for child axes.
    pub(crate) next_reg: VmReg,
    /// Whether this shape is the clause root or a nested edge target.
    pub(crate) step: VmRootStep,
    /// Whether captures in this shape are exported or probed only.
    pub(crate) export_caps: ExportCaps,
    /// Number of capture slots allocated before entering this shape.
    pub(crate) slots_so_far: Count,
    /// Pre-bound whole-node root capture slot (for `ResumeLeaf` `PriorExtreme` preservation).
    pub(crate) prebound_anchor: SlotTarget,
}

/// Context passed when opening one outgoing navigation edge in `VmBuilder`.
#[derive(Clone, Copy)]
pub(crate) struct EmitEdgeCtx {
    /// Whole-node root binding available on entry, if any.
    pub(crate) anchor: SlotTarget,
    /// Source register holding the parent node or token.
    pub(crate) src: VmReg,
    /// Next free VM register index available for this edge.
    pub(crate) next_reg: VmReg,
    /// Whether the enclosing shape exports captures or only probes existence.
    pub(crate) export_caps: ExportCaps,
    /// Number of capture slots allocated before entering this edge.
    pub(crate) slots_so_far: Count,
}

/// Updated register and capture-slot watermarks returned after closing a navigation edge.
#[derive(Clone, Copy)]
pub(crate) struct EmitEdgeOut {
    /// Next free VM register index after emitting this edge.
    pub(crate) next_reg: VmReg,
    /// Updated capture-slot watermark after emitting this edge.
    pub(crate) slots_so_far: Count,
}

/// State held open between `vm_edge::open_edge` and `vm_edge::close_edge` during iterative VM emission.
#[derive(Clone, Copy)]
pub(crate) struct OpenedEdge {
    /// Instruction index of the placeholder axis op to patch on close.
    pub(crate) op_idx: VmOpIdx,
    /// Enclosing anchor passed to `PriorExtreme` range detection.
    pub(crate) anchor: SlotTarget,
    /// `builder.max_slots` before emitting the child target.
    pub(crate) before_max: Count,
    /// Enclosing `next_reg` restored when `sub_export == Probe`.
    pub(crate) orig_next_reg: VmReg,
    /// Enclosing `slots_so_far` restored when `sub_export == Probe`.
    pub(crate) orig_slots_so_far: Count,
    /// Resolved export policy for this edge.
    pub(crate) sub_export: ExportCaps,
    /// Temporary keyed sibling slot added to `builder.live_slots`, if any.
    pub(crate) temp_key_slot: SlotTarget,
    /// Shape emission context for the edge's target shape.
    pub(crate) child_ctx: EmitShapeCtx,
}

/// Shared per-edge lowering metadata passed across axis builders.
pub(crate) struct EdgeEmitSpec {
    /// Source register index.
    pub(crate) src: VmReg,
    /// Destination register index.
    pub(crate) dst: VmReg,
    /// Execution mode resolved from seal and export capabilities.
    pub(crate) exec: AxisExec,
    /// Whether child captures are exported or probed only.
    pub(crate) sub_export: ExportCaps,
    /// Compiled target kind filter.
    pub(crate) kinds: KindFilter,
    /// Token visibility scope for the target.
    pub(crate) tok_scope: TokScope,
    /// Required sibling-position guard for the target.
    pub(crate) pos_filter: SibPosFilter,
    /// Whether this axis pushes the current node onto the ancestor stack.
    pub(crate) push_anc: AncScope,
    /// Whether upward or semantic axes track ancestor pointers.
    pub(crate) sub_anc: AncScope,
    /// Pre-extracted stop kinds for `Outside` edge paths.
    pub(crate) stops: Box<[KindBits]>,
    /// Pre-resolved key origin (`Root` vs `Nested`).
    pub(crate) key_origin: KeyOrigin,
    /// Pre-resolved ancestor memoization edge ID (`EdgeId(0)` if disabled).
    pub(crate) memo_id: EdgeId,
}

/// Iterative work frame for stack-safe `VmBuilder` shape emission.
pub(crate) struct VmEmitFrame {
    /// Remaining outgoing edges in reverse pop order.
    pub(crate) remaining_edges: Vec<CompiledEdge>,
    /// Position of the first capture-dependent edge in original edge order.
    pub(crate) first_cap_dep: Count,
    /// Next edge ordinal to process in original edge order.
    pub(crate) next_pos: Count,
    /// Shape remaining for deferred capture emission once `next_pos == first_cap_dep`.
    pub(crate) cap_shape: CompiledShape,
    /// Whether the shape's capture instruction has already been emitted.
    pub(crate) cap_emitted: Flag,
    /// Resolved bound slot for `cap_shape`.
    pub(crate) bound_slot: SlotTarget,
    /// Effective root anchor passed to post-capture edges.
    pub(crate) post_anchor: SlotTarget,
    /// Emission context for this shape frame.
    pub(crate) ctx: EmitShapeCtx,
    /// Running next free register watermark across sibling edges.
    pub(crate) next_reg: VmReg,
    /// Running capture-slot watermark across sibling edges.
    pub(crate) next_slots: Count,
    /// Opened edge record if this frame was pushed by a parent edge (present on non-root frames).
    pub(crate) opened: OpenedEdgeSlot,
}

/// Optional [`OpenedEdge`] attached to a nested [`VmEmitFrame`].
#[derive(Clone, Copy)]
pub(crate) enum OpenedEdgeSlot {
    /// Root shape frame with no enclosing edge to close.
    Root,
    /// Nested edge target frame that closes `OpenedEdge` upon completion.
    Edge(OpenedEdge),
}

/// Indexed `CompiledFactTest` preserving original order for deterministic cost-rank sorting.
pub(crate) struct IndexedFactTest {
    /// Original ordinal within `shape.fact_tests`.
    pub(crate) orig_idx: Count,
    /// Fact test payload.
    pub(crate) test: CompiledFactTest,
}

/// Paired `(vm_reg, ir_node_idx)` pre-seeded register binding for `ResumeLeaf`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RegNodeBind {
    /// Assigned VM register index.
    pub(crate) reg: VmReg,
    /// Lowered IR node index inside `NodeClauseIr::nodes`.
    pub(crate) node_idx: IrNodeIdx,
}

/// Paired `(slot, ir_node_idx)` pre-bound whole-node capture for `DirectLeaf` / `ResumeLeaf`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SlotNodeBind {
    /// Compact 16-bit capture slot ordinal.
    pub(crate) slot: CaptureSlotU16,
    /// Lowered IR node index inside `NodeClauseIr::nodes`.
    pub(crate) node_idx: IrNodeIdx,
}

/// One sorted `(cid, LeafOverride)` entry in the flat `leaf_overrides` arena.
#[derive(Clone, Copy, Debug)]
pub(crate) struct LeafOverrideEntry {
    /// Compact 16-bit clause ordinal.
    pub(crate) cid: ClauseU16,
    /// Leaf specialization override.
    pub(crate) leaf_override: LeafOverride,
}

/// Finalized clauses, patched `DecisionDag` tables, and coverage summary produced from `ClauseIr`.
pub(crate) struct EmittedPackIr {
    /// Finalized per-clause compiled metadata and `VmTail` bytecode.
    pub(crate) clauses: Vec<CompiledClause>,
    /// Direct-emit slot-binding plans indexed by `plan_id`.
    pub(crate) direct_plans: Box<[DirectPlan]>,
    /// Prefix-handoff resume specs indexed by `spec_id`.
    pub(crate) resume_specs: Box<[DagResumeSpec]>,
    /// Flat arena of sorted `(cid, LeafOverride)` entries indexed by `MultiLeafData`.
    pub(crate) leaf_overrides: Box<[LeafOverrideEntry]>,
    /// Per-clause flag raised iff capture slot `0` is bound strictly on root node `0`.
    pub(crate) slot0_only_on_root: Box<[Flag]>,
    /// Compile-time `DecisionDag` fusion coverage summary.
    pub(crate) coverage: DagCoverageSummary,
}

/// Pre-seeded `ResumeLeaf` handoff specification for one clause.
pub(crate) struct ResumePlanSpec {
    /// Pre-seeded register bindings.
    pub(crate) regs: Box<[RegNodeBind]>,
    /// Pre-bound whole-node captures.
    pub(crate) slots: Box<[SlotNodeBind]>,
    /// Ancestor node indices pushed onto `extra_ancestors`.
    pub(crate) ancs: Box<[IrNodeIdx]>,
    /// Raised iff every pre-bound field edge was `ProbeExists` (stop after first witness).
    pub(crate) probe_once: Flag,
    /// Raised iff any pre-bound field edge is streamed per child.
    pub(crate) streams_child: Flag,
    /// Bitmask of `NodeClauseIr::nodes` indices whose `TrieNode::Field` must set `stream_children = Raised`.
    pub(crate) stream_fields: FieldNodeMask,
}

/// Per-clause leaf emission plan derived directly from `NodeClauseIr` + `always_fields`.
pub(crate) enum ClauseLeafPlan {
    /// Standard `VmTail` execution starting at `pc = 0` with root in register 0 (`SingleLeaf` / `Leaf`).
    VmTail,
    /// 100% DAG-proven direct hit emission (empty `VmProgram`).
    Direct {
        /// Whole-node capture bindings materialized from leaf `field_bindings`.
        binds: Box<[SlotNodeBind]>,
        /// Bitmask of `NodeClauseIr::nodes` indices whose `TrieNode::Field` must set `stream_children = Raised`.
        stream_fields: FieldNodeMask,
    },
    /// Pre-seeded `ResumeLeaf` at `resume_pc = 0` handing off bound field registers/captures to `VmTail`.
    Resume(ResumePlanSpec),
}

/// Paired compiled `VmProgram` and derived [`ClauseLeafPlan`] for one `NodeClauseIr`.
pub(crate) struct CompiledNodeClause {
    /// Emitted `VmTail` bytecode program.
    pub(crate) vm: VmProgram,
    /// Derived leaf specialization plan.
    pub(crate) plan: ClauseLeafPlan,
}

/// Pre-seeded `ResumeLeaf` accumulator populated while emitting `VmTail` for a `NodeClauseIr`.
pub(crate) struct ResumeBuildAcc {
    /// Assigned pre-seeded register bindings (strictly sorted by `reg`).
    pub(crate) regs: Vec<RegNodeBind>,
    /// Pre-bound whole-node captures.
    pub(crate) slots: Vec<SlotNodeBind>,
    /// Ancestor node indices pushed onto `extra_ancestors`.
    pub(crate) ancs: Vec<IrNodeIdx>,
    /// Dedicated pre-seeded register assigned to each `ir.nodes[idx]` (`NO_VM_REG` if unused).
    pub(crate) node_regs: Vec<VmReg>,
    /// Next free scratch VM register (strictly greater than every pre-seeded register in `regs`).
    pub(crate) next_reg: VmReg,
    /// Raised if any pre-bound field edge was `StreamExists`.
    pub(crate) has_stream_exists: Flag,
    /// Raised if any pre-bound field edge was `ProbeExists`.
    pub(crate) has_probe_exists: Flag,
    /// Bitmask of `NodeClauseIr::nodes` indices whose `TrieNode::Field` must stream children.
    pub(crate) stream_fields: FieldNodeMask,
}

/// Extracted per-node VM emission state taken out of `nodes[node_idx]`.
pub(crate) struct NodeVmEmitState {
    /// Own `vm_shape` moved out of `nodes[node_idx]`.
    pub(crate) own_shape: CompiledShape,
    /// Original edge indices parallel to `own_shape.edges`.
    pub(crate) orig_vm_indices: Box<[EdgeOrderIdx]>,
    /// Pre-captured whole-node slot, if any.
    pub(crate) whole_cap: SlotTarget,
    /// Raised iff `whole_cap` was pre-bound in `acc.slots`.
    pub(crate) pre_captured: Flag,
}

/// One outgoing edge of a `ShapeIr` node merged back into exact `edge_order.rs` topological order.
pub(crate) enum MergedEdge {
    /// Always-descended `DagFieldEdge` child node to descend into inline.
    ValidField(IrNodeIdx),
    /// VM edge (`vm_shape.edges` or reconstructed unconsumed `DagFieldEdge`) emitted via `vm::emit_edge`.
    VmEdge(Box<CompiledEdge>),
}

/// Merged outgoing edge paired with its original `edge_order` ordinal.
pub(crate) struct OrderedMergedEdge {
    /// Original `edge_order` ordinal within the parent shape.
    pub(crate) orig_edge_idx: EdgeOrderIdx,
    /// Merged edge action.
    pub(crate) edge: MergedEdge,
}

/// Iterative frame for stack-safe `VmTail` subtree emission across `valid` field nodes.
pub(crate) struct SubtreeEmitFrame {
    /// Own `vm_shape` kept for deferred capture emission.
    pub(crate) own_shape: CompiledShape,
    /// Assigned VM register for this node (`NO_VM_REG` when skipped).
    pub(crate) assigned_reg: VmReg,
    /// Resolved bound capture slot on `own_shape`.
    pub(crate) bound_slot: SlotTarget,
    /// Effective root anchor for post-capture VM edges.
    pub(crate) effective_anchor: SlotTarget,
    /// Position of the first capture-dependent edge in the original ordered sequence.
    pub(crate) first_cap_dep: Count,
    /// Next edge position to process in the original ordered sequence.
    pub(crate) next_pos: Count,
    /// Remaining merged edges in reverse pop order.
    pub(crate) remaining: Vec<OrderedMergedEdge>,
    /// Running capture-slot watermark within this node.
    pub(crate) next_slots: Count,
    /// Raised once `own_shape`'s capture instruction has been emitted.
    pub(crate) emitted_cap: Flag,
}

/// Bundled mutable state for iterative `VmTail` subtree emission (single `&mut` parameter).
pub(crate) struct ResumeVmEmitState {
    /// Active VM instruction builder.
    pub(crate) builder: VmBuilder,
    /// Clause IR nodes mutated during edge extraction and restoration.
    pub(crate) nodes: Box<[ShapeIr]>,
    /// Always-descended field bitmask.
    pub(crate) valid: FieldNodeMask,
    /// Raised iff whole-node captures can be materialized inline.
    pub(crate) can_capture_inline: Flag,
    /// Pre-seeded register/capture/ancestor accumulator.
    pub(crate) acc: ResumeBuildAcc,
}

/// Precomputed topological tree summary over `NodeClauseIr::nodes` under a `valid` bitmask.
#[derive(Clone, Copy)]
pub(crate) struct IrTreeSummary {
    /// Bit `idx` raised iff valid node `idx` has local VM work or an unconsumed `dag_field`.
    pub(crate) local_work_mask: FieldNodeMask,
    /// Bit `idx` raised iff `nodes[idx]`'s subtree under `valid` has any remaining VM work.
    pub(crate) subtree_work_mask: FieldNodeMask,
    /// Bit `idx` raised iff `nodes[idx]`'s subtree under `valid` binds any inline whole-node capture.
    pub(crate) subtree_cap_mask: FieldNodeMask,
    /// Bitmask of valid child nodes whose `TrieNode::Field` must set `stream_children = Raised`.
    pub(crate) stream_fields_mask: FieldNodeMask,
    /// Per-node bitmask of `{idx}` union all valid descendants of `idx`.
    pub(crate) descendants: [FieldNodeMask; MAX_IR_NODES],
}

/// Work item for iterative `CompiledShape` edge-nesting depth computation.
pub(crate) struct ShapeDepthWork<'a> {
    /// Owning IR node ordinal.
    pub(crate) node_idx: IrNodeIdx,
    /// Remaining outgoing edges slice to inspect at `depth`.
    pub(crate) edges: &'a [CompiledEdge],
    /// Current nesting depth beneath the owning IR node.
    pub(crate) depth: Count,
}

/// Deduplicating catalog for `DirectPlan` and `DagResumeSpec` tables.
pub(crate) struct DagTableCatalog {
    /// Interned `DirectPlan` table.
    pub(crate) direct_plans: Vec<DirectPlan>,
    /// Lookup map for `DirectPlan` deduplication.
    pub(crate) direct_map: FxHashMap<DirectPlan, PlanTableId>,
    /// Interned `DagResumeSpec` table.
    pub(crate) resume_specs: Vec<DagResumeSpec>,
    /// Lookup map for `DagResumeSpec` deduplication.
    pub(crate) resume_map: FxHashMap<DagResumeSpec, PlanTableId>,
}

/// Leaf-level patch tallies accumulated across all `DecisionDag` leaves.
#[derive(Clone, Copy, Debug)]
pub(crate) struct LeafPatchCounts {
    /// Count of leaf entries upgraded to `DirectLeaf`.
    pub(crate) direct: Count,
    /// Count of leaf entries upgraded to `ResumeLeaf`.
    pub(crate) resume: Count,
    /// Count of node-only leaf entries executing via `VmTail` matcher.
    pub(crate) matcher: Count,
}

/// Iterative work step for Phase A (`reserve_resume_subtree`) preorder register/capture reservation.
#[derive(Clone, Copy)]
pub(crate) enum ReserveStep {
    /// Visit `node_idx`, recording its inline capture and scheduling its `dag_fields`.
    Node(IrNodeIdx),
    /// Process `nodes[parent_idx].dag_fields[edge_pos]`, reserving child register/ancestor state.
    Edge {
        /// Parent IR node ordinal.
        parent_idx: IrNodeIdx,
        /// Ordinal inside `nodes[parent_idx].dag_fields`.
        edge_pos: Count,
    },
}

/// Reusable scratch buffers for restoring `DagAtom`s back onto a `CompiledShape` in O(A) time.
pub(crate) struct NodeAtomRestoreBuf {
    /// Accumulated `fact_tests` for the current node.
    pub(crate) fact_tests: Vec<CompiledFactTest>,
    /// Accumulated closed `edges` for the current node.
    pub(crate) closed_edges: Vec<CompiledEdge>,
    /// Accumulated positive `matches` regexes for the current node.
    pub(crate) matches: Vec<CompiledRegex>,
    /// Accumulated negative `excludes` regexes for the current node.
    pub(crate) excludes: Vec<CompiledRegex>,
    /// Accumulated positive `source_one_of` word groups for the current node.
    pub(crate) source_one_of: Vec<WordList>,
    /// Accumulated negative `exclude_source_one_of` words for the current node.
    pub(crate) exclude_source: Vec<ByteBox>,
}

/// Prepared leaf-override patch ready to apply onto a single arena `TrieNode`.
#[derive(Clone, Copy)]
pub(crate) enum PreparedLeafPatch {
    /// Single-clause leaf upgraded to `DirectLeaf` or `ResumeLeaf` with its owning clause ID.
    Single(LeafOverrideEntry),
    /// Multi-clause leaf slice range inside `LeafPatchAcc::leaf_overrides`.
    Multi {
        /// Starting offset inside `LeafPatchAcc::leaf_overrides`.
        start: u32,
        /// Number of sorted `(cid, LeafOverride)` entries.
        len: u16,
    },
}

/// Bundled mutable state for leaf-override patching (avoids multi-`&mut` signatures and loop allocations).
pub(crate) struct LeafPatchAcc {
    /// Interned `DirectPlan` and `DagResumeSpec` catalog.
    pub(crate) catalog: DagTableCatalog,
    /// `TrieNode::Field` arena indices requiring `stream_children = Raised`.
    pub(crate) stream_field_nodes: Vec<TrieArenaIdx>,
    /// Flat arena of sorted `(cid, LeafOverride)` entries.
    pub(crate) leaf_overrides: Vec<LeafOverrideEntry>,
    /// Reusable per-leaf override scratch buffer.
    pub(crate) current_overrides: Vec<LeafOverrideEntry>,
    /// Reusable scratch buffer for resolving `DirectPlan` slot bindings.
    pub(crate) direct_binds_buf: Vec<DirectSlotBind>,
    /// Reusable scratch buffer for `DagResumeSpec::trail_indices`.
    pub(crate) trail_indices_buf: Vec<TrailSlot>,
    /// Reusable O(1) lookup map from `TrailSlot` byte to `DenseNodeIdx`.
    pub(crate) trail_to_dense: [DenseNodeIdx; 256],
    /// Reusable scratch buffer for `DagResumeSpec::regs`.
    pub(crate) reg_binds_buf: Vec<DagRegBind>,
    /// Reusable scratch buffer for `DagResumeSpec::slots`.
    pub(crate) slot_binds_buf: Vec<DagSlotBind>,
    /// Reusable scratch buffer for `DagResumeSpec::extra_anc_nodes`.
    pub(crate) anc_nodes_buf: Vec<DenseNodeIdx>,
    /// Leaf-level upgrade counts.
    pub(crate) counts: LeafPatchCounts,
}

/// Flattened node record for single-pass O(V + E) cacheability analysis.
pub(crate) struct CacheNode<'a> {
    /// Borrowed shape at this tree node.
    pub(crate) shape: &'a CompiledShape,
    /// Capture slot bound directly on this node, if any.
    pub(crate) bound_slot: SlotLookup,
    /// Raised when this node lies beneath a bounded quantifier (`First`/`Last`/`Count`/`MoreThan`).
    pub(crate) under_bounded: Flag,
    /// Start index in `edges` for this node's outgoing edges.
    pub(crate) edge_start: GraphEdgeIdx,
    /// Exclusive end index in `edges` for this node's outgoing edges.
    pub(crate) edge_end: GraphEdgeIdx,
    /// Raised if this node or any positive-binding descendant binds the target `sibling` slot.
    pub(crate) binds_sibling_pos: Flag,
}

/// Flattened edge record linking a parent `CacheNode` to its target `CacheNode`.
pub(crate) struct CacheEdge {
    /// Index of the parent node in `nodes`.
    pub(crate) parent_node: GraphNodeIdx,
    /// Index of the target node in `nodes`.
    pub(crate) target_node: GraphNodeIdx,
    /// Raised if the edge can positively bind captures (`bind_seal == Raised`).
    pub(crate) binds_pos: Flag,
    /// Raised if the edge is a non-binding cardinality probe (`Absent` or captureless `Count`/`MoreThan`).
    pub(crate) is_probe_cardinality: Flag,
    /// Owner slot referenced by `EdgeKey::Equal`, if any.
    pub(crate) owner_slot: SlotLookup,
}

/// Owner-slot waiter pairing an owner capture slot with its dependent edge index.
#[derive(Clone, Copy)]
pub(crate) struct OwnerEdgeWaiter {
    /// Owner capture slot referenced by `EdgeKey::Equal`.
    pub(crate) owner: Count,
    /// Dependent edge index in `CacheGraph::edges`.
    pub(crate) edge_idx: GraphEdgeIdx,
}

/// Monotone fixed-point closure of skipped tree nodes and skipped producer slots.
pub(crate) struct SkipClosure {
    /// Per-node skip flag indexed by `CacheGraph::nodes`.
    pub(crate) nodes: Vec<Flag>,
    /// Capture slots bound inside skipped subtrees.
    pub(crate) slots: FxHashSet<Count>,
}

/// Flattened tree arena and dependency index for O(V + E) cacheability analysis.
pub(crate) struct CacheGraph<'a> {
    /// Nodes collected in BFS preorder (parents always precede children).
    pub(crate) nodes: Vec<CacheNode<'a>>,
    /// Directed edges linking parent to child nodes.
    pub(crate) edges: Vec<CacheEdge>,
    /// All capture slots bound anywhere inside the target subtree.
    pub(crate) inner: FxHashSet<Count>,
    /// Flat owner waiter records sorted by `owner` after BFS expansion.
    pub(crate) owner_edges: Vec<OwnerEdgeWaiter>,
}

/// Worklist item for iterative dynamic text-needle slot discovery.
pub(crate) enum NeedleScanItem<'a> {
    /// Inspect join tests and descendant edges on this shape.
    Shape {
        /// Borrowed shape node.
        shape: &'a CompiledShape,
        /// Whether `shape` is the target root or nested.
        origin: NeedleOrigin,
    },
    /// Inspect a single join test for an exact outer-slot text equality.
    Join {
        /// Borrowed join test.
        join: &'a CompiledJoinTest,
        /// Whether `join` belongs to the target root or a nested shape.
        origin: NeedleOrigin,
    },
}

/// Worklist frame for `DescAncScanner`.
#[derive(Clone, Copy)]
pub(crate) struct DescAncFrame<'a> {
    /// Borrowed shape node to inspect.
    pub(crate) shape: &'a CompiledShape,
    /// Cumulative upward (`Parent`) steps taken from the descendant target root.
    pub(crate) upward_steps: AncStepCount,
    /// Cumulative downward (`Field`/`Child`/`Descendant`) steps taken from the target root.
    pub(crate) downward_steps: AncStepCount,
}

/// Stateful scanner computing the maximum ancestor-chain depth required for a descendant target.
pub(crate) struct DescAncScanner<'a> {
    /// Highest ancestor depth required so far.
    pub(crate) need: DescAncDepth,
    /// Pending shape traversal frames.
    pub(crate) stack: Vec<DescAncFrame<'a>>,
}

/// Compile-time span-order lower and upper bounds extracted from `target.join_tests`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct VmDescBounds {
    /// Lower span bound for `desc_dfs` pruning.
    pub(crate) min_bound: DescLowerBound,
    /// Upper span bound for `desc_dfs` pruning.
    pub(crate) max_bound: DescUpperBound,
}

/// Reusable scratch stack for checking whether clauses are syntax-independent without per-clause allocation.
pub(crate) struct SyntaxIndepChecker<'a> {
    /// Reusable value traversal stack.
    pub(crate) value_stack: Vec<&'a MatchValue>,
}

/// Inputs required to classify per-rule chunk-streaming eligibility at pack compile time.
pub(crate) struct ChunkStreamInputs<'a> {
    /// Total compiled rule count.
    pub(crate) rule_count: Count,
    /// Flat compiled clause array.
    pub(crate) clauses: &'a [CompiledClause],
    /// Per-clause flag raised iff capture slot `0` is bound strictly on root node `0`.
    pub(crate) slot0_only_on_root: &'a [Flag],
    /// Indexed binding-root clauses.
    pub(crate) binding_root_clauses: &'a [BindingRootClause],
    /// File-root clause ordinals.
    pub(crate) file_clauses: &'a [ClauseId],
    /// Current-line fused dispatch bucket.
    pub(crate) line_dispatch: &'a FusedBucket,
    /// Preceding-line fused dispatch bucket (`Prev` -> target `i + 1`).
    pub(crate) line_prev_dispatch: &'a FusedBucket,
    /// Following-line fused dispatch bucket (`Next` -> target `i - 1`).
    pub(crate) line_next_dispatch: &'a FusedBucket,
    /// Per-rule exclude clause lists.
    pub(crate) rule_exclude_clauses: &'a [Vec<ClauseId>],
}
