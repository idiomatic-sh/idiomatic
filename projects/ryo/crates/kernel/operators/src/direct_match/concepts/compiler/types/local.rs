//! Compiler-local intermediate data types used by clause, shape, edge, and pushdown passes.

use crate::direct_match::concepts::vm_ir::schema::{CompiledFactConst, EdgeId, JoinAffix, TrieId};
use crate::direct_match::schema::internal::{CompiledEdge, CompiledShape};
use crate::direct_match::schema::{
    CompiledOrGroup, FirstStepSignature, SharedPrefixGroup, TargetKindSummary,
};
use rustc_hash::FxHashSet;
use ryo_language::{Count, FieldCode, Flag, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{Comparison, MatchProperty};

use super::{CostBucket, PendingChildSplit, RarityScore};

/// Owned UTF-8 string wrapper used internally by condition/glob compilation.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in super::super) struct CompilerString(
    /// Underlying owned string.
    pub(in super::super) String,
);

/// Boxed slice of owned byte-string literals.
#[repr(transparent)]
#[derive(Clone, Debug)]
pub(in super::super) struct WordList(
    /// Underlying list of byte words.
    pub(in super::super) Box<[Box<[u8]>]>,
);

/// Partition of compiled OR-groups into file-only guards and node-level groups.
pub(in super::super) struct OrGroupSplit {
    /// OR-groups whose predicates depend solely on file-level properties.
    pub(in super::super) file_or_groups: Vec<CompiledOrGroup>,
    /// OR-groups evaluated against matched syntax nodes.
    pub(in super::super) or_groups: Vec<CompiledOrGroup>,
}

/// Static cost tier used to hoist cheap structural edges ahead of expensive scans.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(in super::super) enum EdgeCostTier {
    /// Pure node-only structural guard with no captures or joins.
    PureNodeGuard = 0,
    /// Node/field edge carrying a selective local or nested filter.
    SelectiveNodeField = 1,
    /// Sibling edge constrained by an equality key.
    KeyedSibling = 2,
    /// General node/field/declaration edge.
    GeneralNodeField = 3,
    /// Non-streaming ancestor guard edge.
    AncestorGuard = 4,
    /// Unkeyed sibling scan edge.
    UnkeyedSibling = 5,
    /// Token-axis navigation or non-node target scan.
    TokenScan = 6,
    /// Descendant scan carrying a positive value filter.
    SelectiveDescendantScan = 7,
    /// Unfiltered positive descendant scan.
    DescendantScan = 8,
    /// Capturing ancestor traversal with nested edges.
    StreamingAncestor = 9,
    /// Negated or zero-count descendant guard.
    AbsentDescendantGuard = 10,
}

/// Sort key for topological cost-based edge hoisting.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(in super::super) struct EdgeOrderKey {
    /// Capture ordering bucket preserving window-sensitive capture order.
    pub(in super::super) cap_bucket: CostBucket,
    /// Static cost tier of the edge.
    pub(in super::super) tier: EdgeCostTier,
    /// Original edge index used as deterministic tie-breaker.
    pub(in super::super) original: Count,
}

/// Temporary slot holding a boxed edge while applying an ordering permutation.
pub(in super::super) enum EdgeSlot {
    /// Edge has already been moved out into the reordered vector.
    Empty,
    /// Boxed edge waiting to be placed at its target position.
    Edge(Box<CompiledEdge>),
}

/// Sort key for dependency-preserving edge ordering during shape validation.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(in super::super) struct ValidateEdgeKey {
    /// Capture preservation priority bucket.
    pub(in super::super) cap: Count,
    /// Navigation axis priority rank.
    pub(in super::super) axis: Count,
    /// Original edge index used as deterministic tie-breaker.
    pub(in super::super) original: Count,
}

/// Evaluation rank of a bound slot during join pushdown.
#[derive(Clone, Copy)]
pub(in super::super) enum EdgeRank {
    /// Slot is not uniquely bound along an unkeyed exists path.
    Unranked,
    /// Slot is uniquely bound at the given pre-order visit rank.
    At(Count),
}

/// Unpacked operand on one side of a candidate join comparison.
pub(in super::super) enum JoinSide {
    /// Operand cannot be lowered into a direct join test.
    Absent,
    /// Operand reads a slot property with an optional affix transform.
    Side {
        /// Capture slot index read by the operand.
        slot: Count,
        /// Property read from the slot.
        prop: MatchProperty,
        /// Optional prefix/suffix/offset transform applied to the value.
        affix: JoinAffix,
    },
}

/// Pair identifying a specific property read of a capture slot.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in super::super) struct SlotProp {
    /// Capture slot index.
    pub(in super::super) slot: Count,
    /// Property read from the slot.
    pub(in super::super) prop: MatchProperty,
}

/// Undirected equality edge between two slot-property pairs.
#[derive(Clone, Copy)]
pub(in super::super) struct EqEdge {
    /// Left-hand slot-property endpoint.
    pub(in super::super) left: SlotProp,
    /// Right-hand slot-property endpoint.
    pub(in super::super) right: SlotProp,
}

/// Member of a transitive equality equivalence class sorted by bind rank.
#[derive(Clone, Copy)]
pub(in super::super) struct GroupMember {
    /// Pre-order bind rank of the slot.
    pub(in super::super) rank: Count,
    /// Capture slot index.
    pub(in super::super) slot: Count,
    /// Property participating in the equality class.
    pub(in super::super) prop: MatchProperty,
}

/// Mutable lookup result for a uniquely bound exists-path shape.
pub(in super::super) enum ShapeSlotMut<'a> {
    /// Slot is missing, duplicated, or not on a pure exists path.
    Absent,
    /// Unique mutable reference to the shape binding the slot.
    Found(&'a mut CompiledShape),
}

/// Optional compiled byte-set extracted for operator spelling intersection.
pub(in super::super) enum ByteSetChoice {
    /// Condition right-hand side is not a constant byte set.
    Absent,
    /// Extracted constant byte set.
    Set(WordList),
}

/// Extracted constant comparison against a slot's field index.
pub(in super::super) enum FieldIndexCmp {
    /// Condition is not a pushable field-index comparison.
    Absent,
    /// Pushable field-index comparison.
    Found {
        /// Capture slot whose field index is tested.
        slot: Count,
        /// Comparison operator normalized with the slot on the left.
        operator: Comparison,
        /// Expected constant field index.
        expected: Count,
    },
}

/// Extracted constant comparison against a slot's syntax fact property.
pub(in super::super) enum FactConstMatch {
    /// Condition is not a pushable constant fact comparison.
    Absent,
    /// Pushable constant fact comparison.
    Found {
        /// Capture slot whose syntax fact is tested.
        slot: Count,
        /// Syntax fact property being tested.
        property: SyntaxProperty,
        /// Comparison operator normalized with the slot on the left.
        operator: Comparison,
        /// Constant value or regex expected by the test.
        expected: CompiledFactConst,
    },
}

/// Tracks whether dispatch-trie construction has ascended above the root node via `TrieNode::Parent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum TrieAscent {
    /// Inspecting the root node itself or descending strictly below it.
    AtOrBelowRoot,
    /// Ascended to an enclosing parent/ancestor; downward multi-valued field and `ChildKind` scans are forbidden.
    AscendedParent,
}

/// Heuristic quality score used to prioritize retained required needles.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(in super::super) struct NeedleScore {
    /// Bonus weight favoring single-alternative needles over disjunctions.
    pub(in super::super) single: Count,
    /// Minimum byte length across alternatives in the needle.
    pub(in super::super) min_len: Count,
    /// Minimum per-alternative maximum byte rarity score.
    pub(in super::super) min_rarity: RarityScore,
    /// Inverted alternative count favoring smaller disjunctions.
    pub(in super::super) inv_count: Count,
}

/// Exact screen-pruning counters recorded by `UnscreenedPackPruner`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) struct PruneStats {
    /// Clauses whose literal screens were completely dropped.
    pub(in super::super) pruned_literal_clauses: Count,
    /// Clauses whose literal screens were narrowed to lazy high-selectivity groups.
    pub(in super::super) lazy_recovered_clauses: Count,
    /// Clauses that had one or more regex screens dropped.
    pub(in super::super) pruned_regex_clauses: Count,
    /// Total literal screen groups dropped across all clauses.
    pub(in super::super) pruned_literal_groups: Count,
    /// Total regex screen references dropped across all clauses.
    pub(in super::super) pruned_regex_refs: Count,
}

/// Output of `prune_screens_for_unscreened_pack`: lazy-recovered clauses plus exact pruning counts.
pub(in super::super) struct PruneOutcome {
    /// Clause indices where lazy literal recovery was applied.
    pub(in super::super) lazy_recovered: FxHashSet<usize>,
    /// Exact screen-pruning counters recorded during pruning.
    pub(in super::super) stats: PruneStats,
}

/// Total-order projection of [`FirstStepSignature`] for deterministic shared-prefix sorting.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(in super::super) enum FirstStepOrder {
    /// First structural edge sorted by axis, field code, seal, element, and target kind.
    Edge {
        /// Navigation axis discriminant.
        axis: Count,
        /// Field code for `Navigation::Field`, or `FieldCode::NO_FIELD`.
        field: FieldCode,
        /// Seal discriminant.
        seal_tag: Count,
        /// Seal count parameter (`Count(0)` for non-count seals).
        seal_count: Count,
        /// Target element discriminant.
        element: Count,
        /// Target kind summary.
        target_kind: TargetKindSummary,
    },
    /// Root-level syntax fact read sorted by `SyntaxProperty`.
    RootFact(SyntaxProperty),
    /// Root-level operator tag test.
    RootTag,
    /// Root-level exact source text or operator spelling test.
    RootTextOrOp,
    /// Root-level regex predicate.
    RootRegex,
    /// Root kind match only.
    RootOnly,
}

/// Named deterministic map key for grouping clauses by `(root_kind, first_step)`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(in super::super) struct SharedPrefixKey {
    /// Root syntax kind code.
    pub(in super::super) root_kind: KindBits,
    /// Total-order projection of the first-step signature.
    pub(in super::super) order: FirstStepOrder,
}

/// Accumulated first-step signature and clause count for one [`SharedPrefixKey`].
#[derive(Clone, Copy)]
pub(in super::super) struct SharedPrefixBucket {
    /// Canonical first-step signature for this group.
    pub(in super::super) first_step: FirstStepSignature,
    /// Number of clauses sharing this prefix.
    pub(in super::super) clauses: Count,
}

/// First-step classification paired with its deterministic total-order key.
#[derive(Clone, Copy)]
pub(in super::super) struct ClassifiedFirstStep {
    /// Canonical first-step signature for profile output.
    pub(in super::super) signature: FirstStepSignature,
    /// Total-order key for map grouping and tie-breaking.
    pub(in super::super) order: FirstStepOrder,
}

/// Shared-prefix group paired with its deterministic tie-break key during sorting.
#[derive(Clone, Copy)]
pub(in super::super) struct RankedPrefixGroup {
    /// Deterministic tie-break key.
    pub(in super::super) key: SharedPrefixKey,
    /// Emitted shared-prefix group entry.
    pub(in super::super) group: SharedPrefixGroup,
}

/// Sentinel parent index for root entries in `TrieBuildState::path_pool`.
pub(in super::super) const NO_DAG_PATH: u32 = u32::MAX;

/// Provenance action recorded along one entry's compile-time dispatch-trie path.
#[derive(Clone, Copy, Debug)]
pub(in super::super) enum DagStepKind {
    /// Descended `Navigation::Field(field)` matching `edge_id` at `trie_node_idx`.
    FieldEdge {
        /// Traversed AST field code.
        field: FieldCode,
        /// Exact compiled edge identity on the source shape.
        edge_id: EdgeId,
        /// Raised iff `by_kind` LUT verified the target's narrow kind set.
        narrow_kind_checked: Flag,
        /// Arena index of the `TrieNode::Field` node.
        trie_node_idx: u32,
    },
    /// Proved a local predicate split on the node bound by `shape_edge_id` (`EdgeId(0)` = root).
    LocalSplit {
        /// Compiled edge identity whose target shape was split (`EdgeId(0)` = clause root).
        shape_edge_id: EdgeId,
        /// Discharged local split kind.
        split: PendingChildSplit,
    },
    /// Multi-branch `ChildKind` barrier preventing downstream child-streaming fields from relying on zero `non_cap_dedup_gen`.
    ChildKindBarrier,
}

/// One immutable node in the parent-linked compile-time DAG provenance arena.
#[derive(Clone, Copy, Debug)]
pub(in super::super) struct DagPathNode {
    /// Parent index in `path_pool`, or [`NO_DAG_PATH`] at root.
    pub(in super::super) parent: u32,
    /// `DagTrail` index holding the active node (`0` = root, `1..MAX_VM_REGS` = descended node).
    pub(in super::super) trail_idx: u8,
    /// `DagTrail` index of the source node before this step.
    pub(in super::super) src_trail_idx: u8,
    /// Provenance action performed at this step.
    pub(in super::super) kind: DagStepKind,
}

/// Compile-time provenance links for every clause entry reaching one allocated trie leaf.
pub(in super::super) struct LeafPathRecord {
    /// Arena index of the allocated `SingleLeaf` or `Leaf` node.
    pub(in super::super) leaf_id: TrieId,
    /// `(cid, path_head)` pairs for every clause reaching `leaf_id`.
    pub(in super::super) entries: Box<[(u16, u32)]>,
}

/// Compile-time mapping from emitted VM instruction indices to exact `CompiledEdge::id`s.
pub(in super::super) struct VmOpMap {
    /// Sorted `(op_pc, edge_id)` pairs for emitted `FieldNode` and `FieldNodeMulti` opcodes.
    pub(in super::super) field_edges: Box<[(u16, EdgeId)]>,
    /// Sorted `(op_pc, shape_edge_id)` pairs for emitted local predicate opcodes (`EdgeId(0)` = root).
    pub(in super::super) local_shapes: Box<[(u16, EdgeId)]>,
}
