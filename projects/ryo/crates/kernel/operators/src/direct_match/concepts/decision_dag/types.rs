//! Passive data structures and transparent domain newtypes for `decision_dag`.

use super::constants::INLINE_STACK_CAP;
use crate::direct_match::concepts::program_ir::constants::MAX_VM_REGS;
use crate::direct_match::concepts::vm_ir::schema::{
    BitWord, ClauseFastGate, ClauseId, DedupGen, TrieId,
};
use crate::direct_match::concepts::vm_trie::schema::{KindLut, LeafOverride, TrieNode};
use ryo_language::walk::concepts::syntax_tree::schema::{NodeFacts, SiblingEdges};
use ryo_language::{Count, FieldCode, Flag};

/// Transparent borrowed 128-bit ASCII bitmap for `decision_dag` pre-filters.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub(super) struct DagAsciiBitmap<'a>(pub(super) &'a [u64; 2]);

/// Transparent single ASCII byte for bitmap lookup in `decision_dag`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DagAsciiByte(pub(super) u8);

/// Transparent borrowed leaf-override lookup table slice.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub(super) struct LeafOverrideTable<'a>(pub(super) &'a [(u16, LeafOverride)]);

/// Transparent signed integer fact value for `SplitKey::FactCmpSpan`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FactSpanInt(pub(super) i64);

/// Dense clause ordinal (`0..u16::MAX`) unpacked from a single-clause trie leaf.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct LeafClauseOrdinal(pub(super) u16);

/// 64-clause bitset word ordinal (`cid >> 6`) inside `admitted_bits`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ClauseWordIndex(pub(super) u16);

/// Index into `DirectProgramBody::direct_plans` or `resume_specs`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PlanTableIndex(pub(super) u16);

/// Ancestor hop distance (`1` = immediate parent) for `TrieNode::Parent`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ParentHops(pub(super) u8);

/// Position on the dispatch path. The next free position marks a saved prefix.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TrailIndex(pub(super) u8);

/// A depth-first branch either reuses a live register or appends a sibling
/// when it becomes active. Node facts belong to the trail alone.
#[derive(Clone, Copy)]
pub(super) enum BranchTarget<Node> {
    /// Reuse an existing register or one populated by the preceding sibling.
    Register(TrailIndex),
    /// Append the next child of a multi-valued field.
    Child(Node),
}

/// Deferred trie branch frame stored on the explicit traversal stack.
#[derive(Clone, Copy)]
pub(super) struct TrieFrame<Node> {
    /// Target trie node identifier.
    pub(super) id: TrieId,
    /// Deduplication generation for non-capturing clauses inherited by this branch.
    pub(super) dedup_gen: DedupGen,
    /// Deduplication generation for capturing/streaming clauses inherited by this branch.
    pub(super) non_cap_dedup_gen: DedupGen,
    /// `DagTrail` watermark to restore when popping this frame.
    pub(super) mark: TrailIndex,
    /// Register to select after rewinding to the saved watermark.
    pub(super) target: BranchTarget<Node>,
}

/// Closed inline stack slot avoiding `Option` and `unsafe`.
#[derive(Clone, Copy)]
pub(super) enum FrameSlot<Node> {
    /// Unused inline slot.
    Empty,
    /// Occupied inline frame.
    Frame(TrieFrame<Node>),
}

/// Pop outcome from `TrieFrameStack`.
pub(super) enum PoppedFrame<Node> {
    /// Stack is empty.
    Empty,
    /// Top deferred branch frame.
    Frame(TrieFrame<Node>),
}

/// Inline-first explicit branch stack avoiding per-file heap allocation on branching tries.
pub(super) struct TrieFrameStack<Node> {
    /// Fixed inline stack slots covering typical branching depth with zero heap allocation.
    pub(super) inline: [FrameSlot<Node>; INLINE_STACK_CAP],
    /// Number of occupied entries in `inline` (`0..=INLINE_STACK_CAP`).
    pub(super) inline_len: Count,
    /// Lazy heap overflow buffer used only when depth exceeds `INLINE_STACK_CAP`.
    pub(super) overflow: Vec<TrieFrame<Node>>,
}

/// One slot in the inline `DagTrail` register stack (zero heap allocation, no `Option`).
#[derive(Clone, Copy)]
pub(super) enum DagTrailSlot<Node> {
    /// Unused trail slot.
    Empty,
    /// Descended node whose full `NodeFacts` have not yet been fetched.
    NodeOnly(Node),
    /// Node with materialized `NodeFacts`.
    Full {
        /// Syntax node handle.
        node: Node,
        /// Cached `NodeFacts` for `node`.
        facts: NodeFacts,
    },
}

/// Materialized node handle and facts returned by `DagTrail` lookup.
#[derive(Clone, Copy)]
pub(super) struct DagResolvedNode<Node> {
    /// Syntax node handle.
    pub(super) node: Node,
    /// Materialized `NodeFacts` for `node`.
    pub(super) facts: NodeFacts,
}

/// Inline stack-allocated register trail recording every node bound along the active DAG path.
pub(super) struct DagTrail<Node> {
    /// Fixed inline register array sized to `MAX_VM_REGS`.
    pub(super) slots: [DagTrailSlot<Node>; MAX_VM_REGS],
    /// Number of populated entries (`1..=MAX_VM_REGS`).
    pub(super) len: TrailIndex,
}

/// Lazily queried sibling-edge availability for the current root node.
#[derive(Clone, Copy)]
pub(super) enum SiblingEdgesCache {
    /// Sibling edges have not yet been queried for this root node.
    Unchecked,
    /// Sibling edges were queried and cached.
    Known(SiblingEdges),
}

/// Fields unpacked from `TrieNode::SingleLeaf`.
#[derive(Clone, Copy)]
pub(super) struct SingleLeafSpec {
    /// Target clause index.
    pub(super) cid: LeafClauseOrdinal,
    /// Admitted-bitset word index.
    pub(super) word: ClauseWordIndex,
    /// Single-bit mask inside `word`.
    pub(super) bit: BitWord,
    /// Precomputed fast gate for `cid`.
    pub(super) gate: ClauseFastGate,
}

/// Parameters for one direct-emit or resume-emit leaf evaluation.
#[derive(Clone, Copy)]
pub(super) struct LeafEmitReq {
    /// Target clause ordinal.
    pub(super) clause_id: ClauseId,
    /// Inline pre-matcher fast gate.
    pub(super) gate: ClauseFastGate,
    /// `plan_id` (for direct emit) or `spec_id` (for resume emit).
    pub(super) table_id: PlanTableIndex,
    /// Non-capturing deduplication generation.
    pub(super) dedup_gen: DedupGen,
    /// Capturing/streaming deduplication generation.
    pub(super) non_cap_dedup_gen: DedupGen,
}

/// Fields unpacked from `TrieNode::Field`.
pub(super) struct FieldBranch<'a> {
    /// Syntax field queried on the active register.
    pub(super) field: FieldCode,
    /// Kind lookup table for matching field children.
    pub(super) by_kind: &'a KindLut,
    /// Wildcard trie for any field child kind.
    pub(super) any_kind: TrieId,
    /// Trie branch taken when the field has zero children.
    pub(super) absent: TrieId,
    /// Trie branch taken when the field has multiple children.
    pub(super) multi_only: TrieId,
    /// Unconditional wildcard branch.
    pub(super) wildcard: TrieId,
    /// Raised iff a descendant `DirectLeaf`/`ResumeLeaf`/`Leaf` captures or resumes on this field.
    pub(super) stream_children: Flag,
}

/// Shared per-field multi-child dispatch parameters.
pub(super) struct MultiFieldCtx<'a> {
    /// Compiled trie node arena.
    pub(super) arena: &'a [TrieNode],
    /// Active trie-liveness bitset.
    pub(super) trie_live: &'a [BitWord],
    /// Unpacked `TrieNode::Field` branch descriptors.
    pub(super) branch: &'a FieldBranch<'a>,
    /// Live `any_kind` target (or `TRIE_EMPTY`).
    pub(super) any_live: TrieId,
    /// Raised iff `any_kind` must be dispatched per child.
    pub(super) any_per_child: Flag,
    /// Raised iff `branch.by_kind` is non-empty.
    pub(super) has_by_kind: Flag,
    /// Raised iff children must stream without kind deduplication.
    pub(super) streaming: Flag,
    /// Base trail length restored before pushing each child.
    pub(super) base_mark: TrailIndex,
    /// Non-capturing deduplication generation for pushed children.
    pub(super) cur_gen: DedupGen,
    /// Capturing/streaming deduplication generation for pushed children.
    pub(super) cur_non_cap_gen: DedupGen,
}

/// Inclusive-start / exclusive-end range of child indices inside `field_buf`.
#[derive(Clone, Copy)]
pub(super) struct ChildBufSlice {
    /// Inclusive starting index inside `field_buf`.
    pub(super) base: Count,
    /// Exclusive ending index inside `field_buf`.
    pub(super) end: Count,
}
