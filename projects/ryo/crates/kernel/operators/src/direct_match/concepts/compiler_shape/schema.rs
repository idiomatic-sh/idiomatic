//! Pure data shapes for shape lowering, condition compilation, pushdown, and edge ordering.

use super::types::{ByteBox, CompilerByte, CompilerBytes, CompilerStr, CostBucket, WordList};
use crate::direct_match::concepts::program_ir::schema::{CompiledEdge, CompiledShape, FactRead};
use crate::direct_match::concepts::vm_ir::schema::{
    CapturePattern, CompiledFactConst, CompiledFactTest, CompiledJoinTest, CompiledRegex,
    JoinAffix, LineExact, OpSpellingFilter, RequiredNeedle,
};
use crate::direct_match::schema::{CompiledCondition, CompiledOrGroup};
use regex_syntax::hir::Hir;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::{Count, FieldCode, Flag, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    Comparison, MatchProperty, MatchValue, Series, StructuralMatch,
};
use ryo_relations::description::types::MultiValuedFields;
use ryo_relations::description::types::WordText;
use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap};

/// Partition of compiled OR-groups into file-only guards and node-level groups.
pub(crate) struct OrGroupSplit {
    /// OR-groups whose predicates depend solely on file-level properties.
    pub(crate) file_or_groups: Vec<CompiledOrGroup>,
    /// OR-groups evaluated against matched syntax nodes.
    pub(crate) or_groups: Vec<CompiledOrGroup>,
}

/// Static cost tier used to hoist cheap structural edges ahead of expensive scans.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum EdgeCostTier {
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct EdgeOrderKey {
    /// Capture ordering bucket preserving window-sensitive capture order.
    pub(crate) cap_bucket: CostBucket,
    /// Static cost tier of the edge.
    pub(crate) tier: EdgeCostTier,
    /// Original edge index used as deterministic tie-breaker.
    pub(crate) original: Count,
}

/// Temporary slot holding a boxed edge while applying an ordering permutation.
pub(crate) enum EdgeSlot {
    /// Edge has already been moved out into the reordered vector.
    Empty,
    /// Boxed edge waiting to be placed at its target position.
    Edge(Box<CompiledEdge>),
}

/// Sort key for dependency-preserving edge ordering during shape validation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ValidateEdgeKey {
    /// Capture preservation priority bucket.
    pub(crate) cap: Count,
    /// Navigation axis priority rank.
    pub(crate) axis: Count,
    /// Original edge index used as deterministic tie-breaker.
    pub(crate) original: Count,
}

/// Evaluation rank of a bound slot during join pushdown.
#[derive(Clone, Copy, Debug)]
pub(crate) enum SlotBindRank {
    /// Slot is not uniquely bound along an unkeyed exists path.
    Unranked,
    /// Slot is uniquely bound at the given pre-order visit rank.
    At(Count),
}

/// Unpacked operand on one side of a candidate join comparison.
pub(crate) enum JoinSide {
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct SlotProp {
    /// Capture slot index.
    pub(crate) slot: Count,
    /// Property read from the slot.
    pub(crate) prop: MatchProperty,
}

/// Undirected equality edge between two slot-property pairs.
#[derive(Clone, Copy, Debug)]
pub(crate) struct EqEdge {
    /// Left-hand slot-property endpoint.
    pub(crate) left: SlotProp,
    /// Right-hand slot-property endpoint.
    pub(crate) right: SlotProp,
}

/// Member of a transitive equality equivalence class sorted by bind rank.
#[derive(Clone, Copy, Debug)]
pub(crate) struct GroupMember {
    /// Pre-order bind rank of the slot.
    pub(crate) rank: Count,
    /// Capture slot index.
    pub(crate) slot: Count,
    /// Property participating in the equality class.
    pub(crate) prop: MatchProperty,
}

/// Optional compiled byte-set extracted for operator spelling intersection.
pub(crate) enum ByteSetChoice {
    /// Condition right-hand side is not a constant byte set.
    Absent,
    /// Extracted constant byte set.
    Set(WordList),
}

/// Extracted constant comparison against a slot's field index.
pub(crate) enum FieldIndexCmp {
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
pub(crate) enum FactConstMatch {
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

/// Tracks whether every ancestor edge along a traversal path stays on an exists-only chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ExistsPathKind {
    /// Every ancestor edge along the path satisfies the exists-path invariant.
    ExistsOnly,
    /// At least one ancestor edge along the path breaks the exists-path invariant.
    NonExists,
}

/// Compiled disjunctive `or` groups along with derived CFG demand.
pub(crate) struct CompiledOrGroups {
    /// Partition of compiled OR-groups into file-only and node-level groups.
    pub(crate) split: OrGroupSplit,
    /// Whether any compiled OR-group condition requires CFG evaluation.
    pub(crate) needs_cfg: Flag,
}

/// Output of compiling a single condition inside an OR-group branch.
pub(crate) struct CompiledOrCondOut {
    /// Compiled condition.
    pub(crate) compiled: CompiledCondition,
    /// Whether this condition requires CFG evaluation.
    pub(crate) needs_cfg: Flag,
    /// Whether this condition depends solely on file-level properties.
    pub(crate) file_only: Flag,
}

/// Scanner state for single-pass glob-to-regex translation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GlobClassState {
    /// Outside any bracket character class.
    Normal,
    /// Immediately after an opening `[`, where `!` translates to `^`.
    ClassStart,
    /// Inside a bracket character class until the matching `]`.
    InClass,
}

/// Worklist item for iterative syntax-fact, metadata, and inline-regex collection.
pub(crate) enum ReadWorkItem<'a> {
    /// Inspect a `MatchValue` expression node paired with whether it sits inside a series.
    Value {
        /// Expression node to inspect.
        value: &'a MatchValue,
        /// Raised when nested inside `Maximum`/`DistinctCount`.
        in_series: Flag,
    },
    /// Inspect a window `Series` expression node.
    Series(&'a Series),
}

/// Passive accumulator gathering syntax fact reads, static condition metadata, and inline regexes.
pub(crate) struct ValReadState<'a> {
    /// Deduplicated set of syntax fact reads.
    pub(crate) reads: BTreeSet<FactRead>,
    /// Deduplicated set of capture slots reading `MatchProperty::Op`.
    pub(crate) op_slots: BTreeSet<Count>,
    /// Inline regex patterns from `CountMatches`/`DistinctMatches`.
    pub(crate) expr_patterns: Vec<CompilerStr<'a>>,
    /// Raised when any subexpression requires physical line-start offsets.
    pub(crate) needs_lines: Flag,
    /// Raised when any subexpression reads `ChildCount`.
    pub(crate) has_child_counts: Flag,
    /// Raised when any subexpression uses `Maximum` or `DistinctCount`.
    pub(crate) has_group_win: Flag,
    /// Raised when any non-series subexpression uses a file-stream operator.
    pub(crate) has_file_stream: Flag,
    /// Reusable traversal worklist stack.
    pub(crate) stack: Vec<ReadWorkItem<'a>>,
}

/// Reusable scratch byte buffer for tuple-set encoding and CI word extraction.
#[repr(transparent)]
pub(crate) struct ByteScratchBuf(
    /// Underlying reusable byte vector.
    pub(crate) Vec<u8>,
);

/// Unified worklist item for single-pass regex target validation without nested traversals.
pub(crate) enum RegexCheckItem<'a> {
    /// Inspect a general expression for nested `CountMatches` / `DistinctMatches`.
    Expr(&'a MatchValue),
    /// Unwrap allowed wrappers on a regex target and validate its inner value.
    Target(&'a MatchValue),
}

/// Flattened BFS node entry recording a shape and its outgoing edge slice range.
pub(crate) struct TreeNode<'a> {
    /// Borrowed shape at this tree node.
    pub(crate) shape: &'a CompiledShape,
    /// Start index in `edges` for this node's outgoing edges.
    pub(crate) edge_start: Count,
    /// Exclusive end index in `edges` for this node's outgoing edges.
    pub(crate) edge_end: Count,
}

/// Flattened BFS edge entry linking a parent `TreeNode` to its target `TreeNode`.
pub(crate) struct TreeEdge<'a> {
    /// Borrowed edge from the shape tree.
    pub(crate) edge: &'a CompiledEdge,
    /// Index of the parent node in `nodes`.
    pub(crate) parent_node: Count,
    /// Index of the target node in `nodes`.
    pub(crate) target_node: Count,
    /// Ordinal index of this edge inside `parent.shape.edges`.
    pub(crate) local_idx: Count,
}

/// Shared BFS arena flattening a `CompiledShape` tree once in O(V + E) time.
pub(crate) struct ShapeTree<'a> {
    /// Nodes in BFS preorder (parents strictly precede children).
    pub(crate) nodes: Vec<TreeNode<'a>>,
    /// Directed edges linking parent to target nodes.
    pub(crate) edges: Vec<TreeEdge<'a>>,
}

/// Bottom-up boolean summary of a `CompiledShape` subtree computed once in O(V + E) time.
#[derive(Clone, Copy, Debug)]
pub(crate) struct HoistSummary {
    /// Raised if `shape` itself has a selective local filter.
    pub(crate) has_local_filter: Flag,
    /// Raised if `shape` or any non-descendant node subtree has a selective filter.
    pub(crate) has_selective_filter: Flag,
    /// Raised if `shape` contains any descendant navigation edge below it.
    pub(crate) has_descendant: Flag,
    /// Raised if `shape` contains any absent/zero-count descendant edge below it.
    pub(crate) has_absent_descendant: Flag,
    /// Raised if `shape` or any descendant edge accesses tokens.
    pub(crate) touches_tokens: Flag,
    /// Raised if `shape` is a pure unkeyed node-only guard chain.
    pub(crate) is_pure_node_chain: Flag,
    /// Raised if `shape` constrains a positive value filter locally or positively below.
    pub(crate) has_positive_value_filter: Flag,
}

/// Placement state of an edge during topological scheduling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EdgePlaceState {
    /// Edge has not been placed into the output order yet.
    Pending,
    /// Edge has already been placed into the output order.
    Placed,
}

/// Half-open index range into a flattened per-node swap array.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct EdgeRange {
    /// Inclusive start offset.
    pub(crate) start: Count,
    /// Exclusive end offset.
    pub(crate) end: Count,
}

/// Pair of sibling edge indices to swap in place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SwapPair {
    /// First sibling edge index.
    pub(crate) lhs: Count,
    /// Second sibling edge index.
    pub(crate) rhs: Count,
}

/// Precomputed immutable swap plan applying every multi-edge node's permutation in one pass.
pub(crate) struct HoistSwapPlan {
    /// Per-node edge range starts (matching BFS node indices) for mapping child nodes.
    pub(crate) edge_starts: Vec<Count>,
    /// Final reordered target BFS node index for each global edge position.
    pub(crate) edge_targets: Vec<Count>,
    /// Per-node slice bounds inside `swaps`.
    pub(crate) swap_ranges: Vec<EdgeRange>,
    /// Flattened swap pairs applied in order to `cur.edges`.
    pub(crate) swaps: Vec<SwapPair>,
}

/// Per-edge bottom-up tiers and slot dependency sets derived from a `ShapeTree`.
pub(crate) struct HoistEdgeInfo {
    /// Precomputed static cost tier per global edge.
    pub(crate) tiers: Vec<EdgeCostTier>,
    /// Positively bound slots per multi-edge parent's outgoing edge.
    pub(crate) bounds: Vec<BTreeSet<Count>>,
    /// Referenced dependency slots per multi-edge parent's outgoing edge.
    pub(crate) deps: Vec<BTreeSet<Count>>,
}

/// Initial direct per-node bound capture slot sets and join dependency slot sets.
pub(crate) struct NodeSlotSets {
    /// Capture slots bound directly by each BFS node.
    pub(crate) bound: Vec<BTreeSet<Count>>,
    /// Join dependency slots referenced directly by each BFS node.
    pub(crate) deps: Vec<BTreeSet<Count>>,
}

/// Composite lookup key pairing a parent BFS node with a capture slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct NodeSlotKey {
    /// Parent BFS node index.
    pub(crate) parent_node: Count,
    /// Bound capture slot.
    pub(crate) slot: Count,
}

/// Priority queue entry ordering ready edges by parent BFS node and deterministic hoist key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ReadyEdgeKey {
    /// Parent BFS node index.
    pub(crate) parent_node: Count,
    /// Deterministic edge hoisting key.
    pub(crate) key: EdgeOrderKey,
}

/// Priority keys and dependency graph inputs prepared for unified Kahn edge scheduling.
pub(crate) struct KahnScheduleInputs {
    /// Deterministic priority key per global edge.
    pub(crate) keys: Vec<EdgeOrderKey>,
    /// Dependent global edge indices for each producer edge.
    pub(crate) dependents: Vec<Vec<Count>>,
    /// Unsatisfied predecessor counts per global edge.
    pub(crate) in_degree: Vec<Count>,
}

/// Per-node edge permutations paired with pre-reordered target BFS node indices.
pub(crate) struct KahnScheduleOutput {
    /// Per-node ordered list of original sibling edge indices.
    pub(crate) node_orders: Vec<Vec<Count>>,
    /// Reordered target BFS node indices aligned with the scheduled edge order.
    pub(crate) reordered_targets: Vec<Count>,
}

/// Precomputed row-independence flags mapped over BFS tree edges.
pub(crate) struct RowIndepPlan {
    /// Per-node start index into `edge_targets`.
    pub(crate) edge_starts: Vec<Count>,
    /// Target BFS node index for each global edge.
    pub(crate) edge_targets: Vec<Count>,
    /// Raised for BFS nodes whose incoming edge is row-independent.
    pub(crate) row_indep: Vec<Flag>,
}

/// Ranked operand side ready for cross-slot join orientation.
pub(crate) struct RankedJoinSide {
    /// Capture slot index.
    pub(crate) slot: Count,
    /// Pre-order evaluation rank of the slot.
    pub(crate) rank: Count,
    /// Property read from the slot.
    pub(crate) prop: MatchProperty,
    /// Optional affix or offset transform applied to the read.
    pub(crate) affix: JoinAffix,
}

/// Target capture slot paired with its oriented compiled join test.
pub(crate) struct OrientedJoinTest {
    /// Capture slot receiving the pushed join test.
    pub(crate) target_slot: Count,
    /// Compiled join test oriented against `target_slot`.
    pub(crate) test: CompiledJoinTest,
}

/// Result of analyzing one condition for cross-slot or self-slot join pushdown.
pub(crate) enum JoinPushOutcome {
    /// Condition cannot be pushed as a VM join test.
    NotPushable,
    /// Condition lowers to an oriented join test without adding an equality edge.
    Push(OrientedJoinTest),
    /// Condition lowers to an oriented join test and a plain equality edge for transitivity.
    PushWithEq {
        /// Oriented target slot and join test.
        oriented: OrientedJoinTest,
        /// Plain equality edge recorded for transitive closure.
        eq_edge: EqEdge,
    },
}

/// DSU member tagged with its eventual representative root index.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DsuMember {
    /// Representative DSU root index.
    pub(crate) root_idx: Count,
    /// Underlying rank-ordered slot-property member.
    pub(crate) member: GroupMember,
}

/// Disjoint-set union table for transitive equality classes over ranked `(slot, property)` pairs.
pub(crate) struct EqClassDsu {
    /// Map from `(slot, property)` to its dense DSU index.
    pub(crate) node_ids: FxHashMap<SlotProp, Count>,
    /// DSU parent links indexed by dense member ID.
    pub(crate) parent: Vec<Count>,
    /// Members tagged with their representative root index.
    pub(crate) members: Vec<DsuMember>,
}

/// Active equivalence class tracked while sweeping rank-sorted DSU members.
#[derive(Clone, Copy, Debug)]
pub(crate) enum ActiveEqGroup {
    /// No equivalence class started yet.
    None,
    /// Current equivalence class root and its earliest-bound member.
    Active {
        /// Representative DSU root index.
        root: Count,
        /// Earliest-bound slot-property member in the class.
        earliest: GroupMember,
    },
}

/// Accumulator verifying that an ASCII character class matches both cases of one letter.
#[derive(Clone, Copy, Debug)]
pub(crate) struct AsciiCiLetterState {
    /// Tracked lowercase ASCII letter byte, or `0` before the first letter is seen.
    pub(crate) lower: CompilerByte,
    /// Whether the lowercase variant has been observed.
    pub(crate) saw_lo: Flag,
    /// Whether the uppercase variant has been observed.
    pub(crate) saw_hi: Flag,
}

/// Reusable scratch state for extracting exact lowercase ASCII words from HIR subtrees.
pub(crate) struct CiWordState<'a> {
    /// DFS worklist stack reused across alternatives and concatenation parts.
    pub(crate) stack: Vec<&'a Hir>,
    /// Output byte buffer accumulating the current lowercased ASCII word.
    pub(crate) buf: ByteScratchBuf,
}

/// Borrowed byte-literal payload extracted from an OR-group branch condition.
#[derive(Clone, Copy, Debug)]
pub(crate) enum ConstBytePayload<'a> {
    /// Single constant byte slice from an equality condition.
    Single(CompilerBytes<'a>),
    /// Non-empty set of constant strings from an `in` condition.
    Set(&'a [WordText]),
}

/// Constant byte equality or membership constraint extracted from an OR-group branch condition.
pub(crate) enum ConstByteConstraint<'a> {
    /// Condition does not yield a pushable non-empty byte-set constraint.
    None,
    /// Extracted slot-property target and candidate byte values.
    Found {
        /// Capture slot and property constrained by the condition.
        target: SlotProp,
        /// Non-empty byte literals allowed by the condition.
        payload: ConstBytePayload<'a>,
    },
}

/// Composite lookup key for the first constant byte constraint per OR-group branch and slot-prop.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct BranchSlotPropKey {
    /// Ordinal index of the OR-group branch.
    pub(crate) branch_idx: Count,
    /// Capture slot and property constrained by the branch condition.
    pub(crate) target: SlotProp,
}

/// Deduced necessary single-slot byte-set union awaiting application onto the root shape.
pub(crate) struct OrUnionPush {
    /// Target capture slot and property.
    pub(crate) target: SlotProp,
    /// Non-empty union of allowed byte literals.
    pub(crate) words: WordList,
}

/// Reusable scratch state for deducing necessary OR-group byte-set unions.
pub(crate) struct OrUnionScratch<'b> {
    /// Deduplication set for candidate `(slot, prop)` pairs in the current group.
    pub(crate) seen_candidates: FxHashSet<SlotProp>,
    /// Candidate `(slot, prop)` pairs extracted from the first branch.
    pub(crate) candidates: Vec<SlotProp>,
    /// First constant byte constraint per `(branch_idx, slot, prop)` in the current group.
    pub(crate) branch_constraints: FxHashMap<BranchSlotPropKey, ConstBytePayload<'b>>,
    /// Deduplication set for union byte slices in the current candidate.
    pub(crate) seen_vals: FxHashSet<CompilerBytes<'b>>,
    /// Accumulated union byte slices for the current candidate.
    pub(crate) union: Vec<CompilerBytes<'b>>,
    /// Deduced necessary unions collected across all processed OR-groups.
    pub(crate) pending: Vec<OrUnionPush>,
}

/// Summary of capture and navigation flags derived from a shape's lowered edges.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ShapeEdgeFlags {
    /// Whether the shape or any binding edge exports captures.
    pub(crate) has_captures: Flag,
    /// Whether any positive node edge navigates `After`.
    pub(crate) requires_after: Flag,
    /// Whether any positive node edge navigates `Before`.
    pub(crate) requires_before: Flag,
    /// Whether evaluating this shape requires parent-pointer tracking.
    pub(crate) needs_parent: Flag,
}

/// Upper bound on capture rows emitted by a lowered structural subtree for one matched owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShapeRowCardinality {
    /// Produces at most one binding row per matched element.
    AtMostOne,
    /// May produce multiple binding rows per matched element.
    Unbounded,
}

/// Active stack frame for iterative structural shape validation.
pub(crate) struct ValidateFrame<'a> {
    /// Compiled shape currently being validated.
    pub(crate) shape: &'a CompiledShape,
    /// Next outgoing edge index to validate.
    pub(crate) edge_idx: Count,
    /// Unique identifier for keying per-frame streaming field checks.
    pub(crate) frame_id: Count,
    /// Accumulated upper-bound row cardinality for `shape`.
    pub(crate) cardinality: ShapeRowCardinality,
    /// Whether `shape` exports any non-key-only capture slot.
    pub(crate) has_exported_cap: Flag,
    /// Count of unbounded unkeyed streaming axes seen on `shape`.
    pub(crate) unbounded_axes: Count,
    /// Saved undo-log length for `seen` before descending into the current edge.
    pub(crate) child_seen_save: Count,
    /// Saved undo-log length for `avail` before descending into the current edge.
    pub(crate) child_avail_save: Count,
}

/// Composite lookup key tracking single-valued streaming fields used per validation frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct FrameFieldKey {
    /// Validation frame identifier.
    pub(crate) frame_id: Count,
    /// Grammar field code.
    pub(crate) field: FieldCode,
}

/// Passive state for single-pass iterative structural shape validation.
pub(crate) struct ValidateState<'a> {
    /// Currently live bound slots along active binding paths.
    pub(crate) seen: BTreeSet<Count>,
    /// Undo log of insertions into `seen` for non-binding branch rollback.
    pub(crate) seen_log: Vec<Count>,
    /// Maps each live bound slot to its index in `seen_log` for O(1) subtree-binding checks.
    pub(crate) bound_at_idx: FxHashMap<Count, Count>,
    /// Slots available as keyed-edge owners at the current traversal point.
    pub(crate) avail: BTreeSet<Count>,
    /// Undo log of insertions into `avail` for non-binding branch rollback.
    pub(crate) avail_log: Vec<Count>,
    /// Streaming single-valued field axes already used per frame.
    pub(crate) streaming_fields: FxHashSet<FrameFieldKey>,
    /// Grammar field multiplicity metadata.
    pub(crate) multi_valued_fields: MultiValuedFields,
    /// Monotonic frame identifier counter.
    pub(crate) next_frame_id: Count,
    /// Explicit iterative DFS validation frame stack.
    pub(crate) stack: Vec<ValidateFrame<'a>>,
}

/// Producer record mapping a bound capture slot to its exporting sibling edge index.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct SlotProducer {
    /// Bound capture slot exported by the edge.
    pub(crate) slot: Count,
    /// Ordinal index of the exporting sibling edge.
    pub(crate) edge_idx: Count,
}

/// Dependency record linking a sibling edge to an external keyed-edge owner slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct EdgeOwnerReq {
    /// Ordinal index of the dependent sibling edge.
    pub(crate) edge_idx: Count,
    /// Required external owner capture slot.
    pub(crate) owner: Count,
}

/// Passive state for topological sibling-edge ordering during shape validation.
pub(crate) struct EdgeTopoState {
    /// Flat sorted index of `(slot, producer_edge_idx)` records.
    pub(crate) producers: Vec<SlotProducer>,
    /// Flat list of `(dependent_edge_idx, required_owner_slot)` records.
    pub(crate) owner_reqs: Vec<EdgeOwnerReq>,
    /// Adjacency lists from producer edge index to dependent edge indices.
    pub(crate) dependents: Vec<Vec<Count>>,
    /// Remaining unsatisfied predecessor count per edge index.
    pub(crate) in_degree: Vec<Count>,
    /// Reusable deduplication set for predecessor edges of the current edge.
    pub(crate) seen_preds: FxHashSet<Count>,
    /// Reusable scratch set of slots bound along binding-seal paths in one edge target.
    pub(crate) bound_scratch: FxHashSet<Count>,
    /// Reusable scratch set of external owner slots referenced in one edge subtree.
    pub(crate) owners_scratch: FxHashSet<Count>,
    /// Min-heap of ready edges ordered by deterministic validation key.
    pub(crate) ready: BinaryHeap<Reverse<ValidateEdgeKey>>,
}

/// Pre-parse screening tier applied while lowering a structural shape node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScreenTier {
    /// Clause root: screens positive literals, CI words, and whole-file regexes.
    Root,
    /// Non-root positive branch: screens positive literals and CI words.
    PositiveChild,
    /// Non-positive branch: skips pre-parse screening.
    Unscreened,
}

/// Accumulated local tests lowered from a `StructuralMatch`'s test list.
pub(crate) struct ShapeTestAccum {
    /// Required structural tags.
    pub(crate) tags: Vec<KindBits>,
    /// Intersected operator spelling filter.
    pub(crate) op_spellings: OpSpellingFilter,
    /// Excluded operator spellings.
    pub(crate) exclude_op_spellings: Vec<ByteBox>,
    /// Required source-text disjunction groups.
    pub(crate) source_one_of: Vec<WordList>,
    /// Excluded source-text literals.
    pub(crate) exclude_source_one_of: Vec<ByteBox>,
    /// Positive regex/prefix/suffix tests.
    pub(crate) matches: Vec<CompiledRegex>,
    /// Negative regex/prefix/suffix tests.
    pub(crate) excludes: Vec<CompiledRegex>,
    /// Required byte needles derived from positive regexes.
    pub(crate) needles: Vec<RequiredNeedle>,
    /// Whether the shape requires matching at the start of a line.
    pub(crate) line_head: Flag,
    /// Optional exact line-number constraint.
    pub(crate) line_exact: LineExact,
    /// Capture group extraction pattern, if any.
    pub(crate) capture_pattern: CapturePattern,
    /// Inline constant fact tests.
    pub(crate) fact_tests: Vec<CompiledFactTest>,
    /// Inline structural join tests.
    pub(crate) join_tests: Vec<CompiledJoinTest>,
}

/// Unpacked fields of a `StructuralTest::Join` entry.
#[derive(Clone, Copy, Debug)]
pub(crate) struct JoinTestSpec {
    /// Other capture slot referenced by the join.
    pub(crate) other_slot: Count,
    /// Property read from `other_slot`.
    pub(crate) other_prop: MatchProperty,
    /// Property read from the current shape.
    pub(crate) self_prop: MatchProperty,
    /// Comparison operator between properties.
    pub(crate) comparison: Comparison,
}

/// Deferred assembly frame for iterative `compile_root_shape`.
pub(crate) struct CompileShapeFrame<'a> {
    /// Original source shape awaiting assembled child edges.
    pub(crate) shape: &'a StructuralMatch,
    /// Partially assembled shape awaiting child edges and derived flags.
    pub(crate) partial: CompiledShape,
}

/// Worklist item for stack-independent iterative `CompiledShape` lowering.
pub(crate) enum CompileShapeStep<'a> {
    /// Lower `shape` under the given pre-parse screening `tier`.
    Enter {
        /// Structural shape to enter.
        shape: &'a StructuralMatch,
        /// Pre-parse screening tier applied to `shape`.
        tier: ScreenTier,
    },
    /// Assemble `CompiledEdge`s from compiled child results and construct `CompiledShape`.
    Finish(Box<CompileShapeFrame<'a>>),
}

/// Owned iterative lowering work buffers for `compile_root_shape`.
pub(crate) struct ShapeLowerWork<'s> {
    /// Explicit DFS worklist stack.
    pub(crate) work: Vec<CompileShapeStep<'s>>,
    /// Post-order compiled child shapes awaiting parent assembly.
    pub(crate) results: Vec<CompiledShape>,
    /// Reusable edge buffer assembled per finished shape frame.
    pub(crate) edges_scratch: Vec<CompiledEdge>,
    /// Reusable local predicate accumulator drained per entered shape.
    pub(crate) acc: ShapeTestAccum,
}
