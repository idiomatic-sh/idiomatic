//! Passive data types and reusable per-file scratch buffers for the flat register VM matcher.

use super::constants::{DIRECT_ITEMS_SLOTS, SIBLING_INDEX_SLOTS};
use crate::direct_match::concepts::vm_ir::schema::{
    AxisExec, EdgeId, KindFilter, VmProgram,
};
use crate::direct_match::schema::{
    BoundSlot, ClauseId, MAX_VM_REGS, MatcherTiming, Nanos, NodeIdentity, SourceBytes,
    StructuralHit,
};
use crate::direct_walk::schema::AncestorFrame;
use compact_str::CompactString;
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_stream::schema::{ExpressionKey, FloatPrecision};
use ryo_language::walk::concepts::syntax_tree::schema::{
    KindMask, NodeFacts, SyntaxToken, TokenSelection,
};
use ryo_language::{ByteSpan, Count, Flag, KindBits};
use ryo_plan::pattern_plan::types::{MatchElement, MatchProperty};

/// Whether the matcher session should cache direct tokens on the currently visited root node.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RootTokenCache {
    /// Cache `TokenSelection::All` on the visited root node across multiple clauses.
    Cache,
    /// Query tokens directly without caching on the visited root node.
    #[default]
    Direct,
}

/// Per-node borrowed traversal context slices (pure data, zero dependencies).
#[derive(Debug)]
pub struct NodeStep<'a, Node> {
    /// Original UTF-8 source bytes.
    pub source: SourceBytes<'a>,
    /// Lazily populated line-start offsets.
    pub line_starts: &'a mut Vec<Count>,
    /// Ancestors borrowed from `direct_walk`.
    pub base_ancestors: &'a [AncestorFrame<Node>],
    /// Extra ancestors pushed while descending.
    pub extra_ancestors: &'a mut Vec<AncestorFrame<Node>>,
    /// Source line tokens populated during `line` root evaluation (`prev`/`next` line axes).
    pub line_tokens: &'a [SyntaxToken],
    /// Granular per-concept matcher timing adapter (`Unobserved` has zero overhead).
    pub timing: MatcherTiming<'a>,
}

/// Transparent VM register index.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RegIdx(pub(super) u8);

/// Transparent VM sub-block instruction length.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SubLen(pub(super) u16);

/// Transparent VM program-counter index stored in continuation frames.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct PcPos(pub(super) u16);

/// Transparent index into `VmProgram::joins`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct JoinIdx(pub(super) u16);

/// Transparent 64-bit sibling-key hash bucket key.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) struct KeyHash(pub(super) u64);

/// Transparent IEEE-754 double bit representation for exact expression literal keys.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct DoubleBits(pub(super) u64);

/// Transparent signed integer scalar used in sibling keys and pushed join comparisons.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct KeyNum(pub(super) i64);

/// Transparent owned byte slice for exact sibling key equality checks.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct KeyBytes(pub(super) Box<[u8]>);

/// Transparent owned text slice for exact expression key equality checks.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct MatchKeyText(pub(super) Box<str>);

/// Transparent owned float canonical key text for pushed join comparisons.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct FloatKeyText(pub(super) String);

/// Optional monotonic nanosecond timestamp recorded only when `MatcherTiming::Active`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TimeStamp {
    Unobserved,
    Recorded(Nanos),
}

/// Optional active root node tracked by `MatcherState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum RootNode<Node> {
    #[default]
    Unset,
    Bound(Node),
}

/// Control-flow signal returned by VM opcode execution.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum MatchFlow {
    Continue,
    Stop,
}

/// Outcome of the inline single-child `FieldNode` fast path.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum FastFieldStep {
    Fallthrough,
    ReturnContinue,
    Advance,
}

/// Step outcome returned by `AxisSession` candidate evaluation.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum AxisStep {
    More,
    Done,
    Abort,
    PropagateStop,
}

/// Ancestor navigation mode (`parent`, `nearest`, `ancestor`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum AncMode {
    Parent,
    Nearest,
    Ancestor,
}

/// Whether `desc_dfs` is visiting the starting owner node or a strict descendant.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum DescRootStep {
    Root,
    Nested,
}

/// Outcome of projecting a cached direct item into a VM candidate.
#[derive(Clone, Copy)]
pub(super) enum CandFound<Node> {
    Absent,
    Found(Cand<Node>),
}

/// Outcome of looking up a bound capture slot in `MatcherState::slots`.
#[derive(Clone, Copy)]
pub(super) enum SlotLookup<Node> {
    Absent,
    Found(BoundSlot<Node>),
}

/// Candidate value held in a VM register.
#[derive(Clone, Copy)]
pub(super) enum Cand<Node> {
    Node {
        node: Node,
        facts: NodeFacts,
        fi: Count,
    },
    Token {
        owner: AncestorFrame<Node>,
        token: SyntaxToken,
        fi: Count,
        pos: Count,
    },
}

/// Projected span, identity, and field ordinal for a candidate.
#[derive(Clone, Copy)]
pub(super) struct CandMeta {
    pub(super) span: ByteSpan,
    pub(super) id: NodeIdentity,
    pub(super) fi: Count,
}

/// Exact literal element inside an expression sibling key.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum ExactKeyLiteral {
    Integer(MatchKeyText),
    Double(DoubleBits),
}

/// Owned exact sibling key compared during `EndSub` verification.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum EdgeKeyOwned {
    Bytes(KeyBytes),
    Number(KeyNum),
    Text(CompactString),
    Expr {
        shape: MatchKeyText,
        literals: Box<[ExactKeyLiteral]>,
    },
    Wild,
}

/// Active exact key filter pushed onto `MatcherState::key_stack`.
pub(super) struct ActiveKeyFilter {
    pub(super) depth: Count,
    pub(super) sibling: Count,
    pub(super) property: MatchProperty,
    pub(super) wanted: EdgeKeyOwned,
}

/// Saved ancestor-stack delta for restoring ancestors across `Stream` continuations.
#[derive(Clone, Copy)]
pub(super) enum AncDelta {
    Unchanged,
    Pushed {
        saved_extra_len: Count,
    },
    Truncated {
        saved_base_len: Count,
        ne: Count,
        tail_start: Count,
        tail_len: Count,
    },
}

/// Active continuation frame on the VM continuation stack.
#[derive(Clone, Copy)]
pub(super) enum EndFrame {
    Emit,
    Probe {
        hit: Flag,
    },
    Stream {
        cont_pc: Count,
        anc_delta: AncDelta,
        cand_hit: Flag,
    },
    Collect {
        base_slot_len: Count,
        cand_hit: Flag,
    },
    CollectKeys {
        base_slot_len: Count,
        sibling: Count,
        property: MatchProperty,
        idx: Count,
    },
}

/// Cached direct child node or lexical token of a parent node.
#[derive(Clone, Copy)]
pub(super) enum CachedDirectItem<Node> {
    Node {
        node: Node,
        facts: NodeFacts,
        idx: Count,
    },
    Token {
        token: SyntaxToken,
        idx: Count,
    },
}

/// Token granularity cached inside a `DirectItemsSlot`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum DirectItemsMode {
    #[default]
    NodesOnly,
    SignificantTokens,
    AllTokens,
}

/// One slot in the 8-entry direct-items LRU cache.
pub(super) struct DirectItemsSlot<Node> {
    pub(super) owner: RootNode<Node>,
    pub(super) mode: DirectItemsMode,
    pub(super) sorted_by_start: Flag,
    pub(super) items: Vec<CachedDirectItem<Node>>,
}

/// 8-slot direct-items cache owned by `MatcherState`.
pub(super) struct DirectItemsCache<Node> {
    pub(super) slots: [DirectItemsSlot<Node>; DIRECT_ITEMS_SLOTS],
    pub(super) next_evict: Count,
}

/// Cache key identifying a `(parent_node, edge_id, mode)` sibling hash index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SiblingIndexTag<Node> {
    pub(super) owner: RootNode<Node>,
    pub(super) edge: EdgeId,
    pub(super) mode: DirectItemsMode,
}

/// Bucket storage for a hashed sibling key.
pub(super) enum SiblingBucket {
    One(Count),
    Many(Vec<Count>),
}

/// Cached per-item key hash in the small-list inline array.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CachedKeyHash {
    Absent,
    Wild,
    Hash(KeyHash),
}

/// One slot in the 8-entry sibling key hash cache.
pub(super) struct SiblingKeyIndex<Node> {
    pub(super) tag: SiblingIndexTag<Node>,
    pub(super) buckets: FxHashMap<KeyHash, SiblingBucket>,
    pub(super) wildcards: Vec<Count>,
    pub(super) item_hashes: Vec<CachedKeyHash>,
}

/// Result of selecting a slot in `SiblingKeyCache`.
#[derive(Clone, Copy)]
pub(super) struct SlotSelect {
    pub(super) idx: Count,
    pub(super) hit: Flag,
}

/// 8-slot sibling key hash cache owned by `MatcherState`.
pub(super) struct SiblingKeyCache<Node> {
    pub(super) slots: [SiblingKeyIndex<Node>; SIBLING_INDEX_SLOTS],
    pub(super) active: Count,
    pub(super) next_evict: Count,
}

/// Reusable per-file VM state owned by `MatcherSessionService` (zero per-node allocations).
pub(super) struct MatcherState<Node> {
    pub(super) root_node: RootNode<Node>,
    pub(super) root_tokens: Vec<SyntaxToken>,
    pub(super) root_tokens_valid: Flag,
    pub(super) cache_root_tokens: RootTokenCache,
    pub(super) sibling_index: SiblingKeyCache<Node>,
    pub(super) nodes_buf: Vec<Node>,
    pub(super) toks_buf: Vec<SyntaxToken>,
    pub(super) sib_scratch: Vec<CachedDirectItem<Node>>,
    pub(super) direct_items: DirectItemsCache<Node>,
    pub(super) regs: Vec<Cand<Node>>,
    pub(super) slots: Vec<BoundSlot<Node>>,
    pub(super) conts: [EndFrame; MAX_VM_REGS],
    pub(super) cont_end_pc: [PcPos; MAX_VM_REGS],
    pub(super) cont_depth: Count,
    pub(super) snap_slots: Vec<BoundSlot<Node>>,
    pub(super) snap_ends: Vec<Count>,
    pub(super) key_stack: Vec<ActiveKeyFilter>,
    pub(super) anc_save: Vec<AncestorFrame<Node>>,
    pub(super) anc_pool: Vec<Box<[KindBits]>>,
}

/// Per-call pure-data execution context passed through VM dispatch (zero dependencies).
pub(super) struct VmRun<'a, 'b, Node> {
    pub(super) step: &'a mut NodeStep<'b, Node>,
    pub(super) orig_base: &'b [AncestorFrame<Node>],
    pub(super) prog: &'a VmProgram,
    pub(super) cid: ClauseId,
    pub(super) uses_index: Flag,
    pub(super) anc_count_slots: &'a [Count],
    pub(super) hits: &'a mut Vec<StructuralHit<Node>>,
}

/// Unified `Seal` quantifier frame tracking candidate counts and slot snapshots.
pub(super) struct AxisSession {
    pub(super) dst: Count,
    pub(super) sub_pc: Count,
    pub(super) cont_pc: Count,
    pub(super) end_pc: PcPos,
    pub(super) exec: AxisExec,
    pub(super) saved_slots: Count,
    pub(super) cand_count: Count,
    pub(super) snap_base_slots: Count,
    pub(super) snap_base_ends: Count,
    pub(super) anc_delta: AncDelta,
    pub(super) key_pushed: Flag,
}

/// Borrowed descendant DFS configuration.
#[derive(Clone, Copy)]
pub(super) struct DescCtx<'a> {
    pub(super) element: MatchElement,
    pub(super) kinds: &'a KindFilter,
    pub(super) selection: TokenSelection,
    pub(super) stops: &'a [KindBits],
    pub(super) skip_mask: KindMask,
}

/// Temporarily taken direct-item vector during keyed index construction.
pub(super) enum OwnedItems<Node> {
    Borrowed,
    Taken(Vec<CachedDirectItem<Node>>),
}

/// Fast-path single-bucket lookup outcome for keyed siblings.
pub(super) enum SingleBucketHit {
    Miss,
    One(Count),
    Multi,
}

/// Hashed sibling key for bucket lookup.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum HashedKey {
    Hash(KeyHash),
    Wild,
}

/// Outcome of probing a keyed sibling property on a bound slot.
pub(super) enum MatchKeyProbe<T> {
    Absent,
    Present(T),
}

/// Stack-allocated slot for small-list keyed sibling probing.
#[derive(Clone, Copy)]
pub(super) enum SmallSlot<Node> {
    Empty,
    Filled(CachedDirectItem<Node>),
}

/// Bundled arguments for small-list keyed sibling fast paths.
pub(super) struct SmallKeyedArgs<Node> {
    pub(super) parent: AncestorFrame<Node>,
    pub(super) sidx: Count,
    pub(super) opos: Count,
    pub(super) n_items: Count,
    pub(super) tag: SiblingIndexTag<Node>,
    pub(super) sibling: Count,
    pub(super) ob: BoundSlot<Node>,
    pub(super) property: MatchProperty,
    pub(super) reverse_last: Flag,
}

/// Value read from a candidate or bound slot during a pushed join comparison.
pub(super) enum JoinVal<'a> {
    Num(KeyNum),
    Bytes(SourceBytes<'a>),
    Compact(CompactString),
    Float {
        key: FloatKeyText,
        precision: FloatPrecision,
    },
    Expr(ExpressionKey),
}

/// Outcome of reading a join comparison value.
pub(super) enum JoinValFound<'a> {
    Absent,
    Found(JoinVal<'a>),
}
