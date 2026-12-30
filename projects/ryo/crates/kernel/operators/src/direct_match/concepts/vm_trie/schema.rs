//! Pure passive `DispatchTrie` & `DecisionDag` IR (`TrieNode`, `SplitKey`, `ClauseSet`, `DirectPlan`, `DagResumeSpec`).

use crate::direct_match::concepts::vm_ir::schema::{
    ClauseFastGate, CompiledFactTest, CompiledRegex, KindFilter, TrieId,
};
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_tree::schema::SemanticEdge;
use ryo_language::{FieldCode, Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::Comparison;

/// Sentinel `plan_id` for the zero-indirection root-only slot-0 `DirectLeaf` fast path.
pub(crate) const DIRECT_PLAN_ROOT_SLOT0: u16 = u16::MAX;

/// Maximum number of live trail nodes carried inline in one `DagResumeHit<Node>`.
pub(crate) const MAX_DAG_RESUME_NODES: usize = 8;

/// Packed `(word_idx, mask)` bitmask over contiguous-kind `ClauseId`s with inline 1-word fast-path.
#[derive(Clone, Debug)]
pub(crate) struct ClauseSet {
    /// First 64-clause word index.
    pub(crate) word0: u16,
    /// Bitmask for clauses in `word0`.
    pub(crate) mask0: u64,
    /// Additional `(word_idx, mask)` pairs when clauses span multiple 64-clause words.
    pub(crate) extra: Box<[(u16, u64)]>,
}

/// One capture slot populated directly from the active `DagTrail` into `MatchedHits`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct DirectSlotBind {
    /// Target capture slot ordinal.
    pub(crate) slot: u16,
    /// Index inside `DagTrail` (`0` = root, `1..MAX_VM_REGS` = descended child/parent).
    pub(crate) trail_idx: u8,
}

/// Direct-emit hit specification for a 100% DAG-proven clause (zero `matcher` call).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct DirectPlan {
    /// Ordered `(slot, trail_idx)` bindings written into `MatchedHits`.
    pub(crate) binds: Box<[DirectSlotBind]>,
    /// Raised iff at least one binding reads a non-root trail entry (`trail_idx > 0`).
    pub(crate) captures_child: Flag,
}

/// Pre-seeded VM register mapping one live register to an index in `DagResumeHit::nodes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct DagRegBind {
    /// Target VM register index (`0..MAX_VM_REGS`).
    pub(crate) reg: u8,
    /// Index inside `DagResumeHit::nodes` (`0..MAX_DAG_RESUME_NODES`).
    pub(crate) node_idx: u8,
}

/// Pre-seeded capture slot mapping one slot to an index in `DagResumeHit::nodes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct DagSlotBind {
    /// Target capture slot ordinal.
    pub(crate) slot: u16,
    /// Index inside `DagResumeHit::nodes` (`0..MAX_DAG_RESUME_NODES`).
    pub(crate) node_idx: u8,
}

/// Pre-seeded prefix handoff specification for resuming a clause in `matcher` at `resume_pc`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct DagResumeSpec {
    /// First VM instruction index after the DAG-proven prefix.
    pub(crate) resume_pc: u16,
    /// Trail indices copied into `DagResumeHit::nodes` (`1..=MAX_DAG_RESUME_NODES`).
    pub(crate) trail_indices: Box<[u8]>,
    /// VM registers pre-seeded from `DagResumeHit::nodes` before executing `resume_pc`.
    pub(crate) regs: Box<[DagRegBind]>,
    /// Capture slots pre-seeded from `DagResumeHit::nodes` before executing `resume_pc`.
    pub(crate) slots: Box<[DagSlotBind]>,
    /// Indices into `DagResumeHit::nodes` pushed onto `extra_ancestors` before executing `resume_pc`.
    pub(crate) extra_anc_nodes: Box<[u8]>,
    /// Raised iff the skipped prefix contained a non-capturing `ProbeExists` edge.
    pub(crate) probe_once: Flag,
    /// Raised iff the skipped prefix traversed at least one non-root `Field` edge.
    pub(crate) streams_child: Flag,
}

/// Compact single-clause direct-emit leaf payload (100% DAG-proven, zero `matcher` call).
#[derive(Clone, Copy, Debug)]
pub(crate) struct DirectLeafData {
    /// Zero-based clause ordinal.
    pub(crate) cid: u16,
    /// Admitted-mask word index (`cid >> 6`).
    pub(crate) word: u16,
    /// Admitted-mask bit (`1 << (cid & 63)`).
    pub(crate) bit: u64,
    /// Inline fast-gate pre-check.
    pub(crate) gate: ClauseFastGate,
    /// Index into `DirectProgramBody::direct_plans`, or [`DIRECT_PLAN_ROOT_SLOT0`].
    pub(crate) plan_id: u16,
}

/// Compact single-clause resume leaf payload (DAG-matched prefix handed off at `resume_pc`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct ResumeLeafData {
    /// Zero-based clause ordinal.
    pub(crate) cid: u16,
    /// Admitted-mask word index (`cid >> 6`).
    pub(crate) word: u16,
    /// Admitted-mask bit (`1 << (cid & 63)`).
    pub(crate) bit: u64,
    /// Inline fast-gate pre-check.
    pub(crate) gate: ClauseFastGate,
    /// Index into `DirectProgramBody::resume_specs`.
    pub(crate) spec_id: u16,
}

/// Per-clause execution override attached to a multi-clause `TrieNode::Leaf`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LeafOverride {
    /// Emit directly into `MatchedHits` using `DirectProgramBody::direct_plans[plan_id]`.
    Direct(u16),
    /// Resume in `matcher` using `DirectProgramBody::resume_specs[spec_id]`.
    Resume(u16),
}

/// Multi-clause leaf payload pairing the clause bitset with an index slice into `leaf_overrides`.
#[derive(Clone, Debug)]
pub(crate) struct MultiLeafData {
    /// Packed bitset of candidate clauses reaching this leaf.
    pub(crate) clauses: ClauseSet,
    /// Start index into `DirectProgramBody::leaf_overrides`.
    pub(crate) overrides_start: u32,
    /// Number of sorted `(cid, LeafOverride)` entries in `DirectProgramBody::leaf_overrides`.
    pub(crate) overrides_len: u16,
}

/// Result of looking up a clause's execution mode inside a multi-clause `TrieNode::Leaf`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LeafOverrideLookup {
    /// Run standard `matcher::match_root` from `pc = 0`.
    Matcher,
    /// Emit directly into `MatchedHits` using `plan_id`.
    Direct(u16),
    /// Resume in `matcher` using `spec_id`.
    Resume(u16),
}

/// Compact inline entry for `TextTrie::Small` with inline length and first-byte pre-filters.
#[derive(Clone, Debug)]
pub(crate) struct SmallTextEntry {
    /// Leading byte of `word` (or `0` for empty).
    pub(crate) first_byte: u8,
    /// Byte length of `word` (`u16::MAX` if truncated).
    pub(crate) len: u16,
    /// Target child trie node when `word` matches.
    pub(crate) id: TrieId,
    /// Exact UTF-8 bytes matched by this entry.
    pub(crate) word: Box<[u8]>,
}

/// Boxed payload for `TextTrie::Small` (keeps `TextTrie` 24 bytes and `TrieNode` compact).
#[derive(Clone, Debug)]
pub(crate) struct SmallTextData {
    /// Bitmask of valid byte lengths (`< 64`).
    pub(crate) len_mask: u64,
    /// 128-bit ASCII first-byte filter mask (`[u64::MAX; 2]` if any key is non-ASCII/empty).
    pub(crate) first_byte: [u64; 2],
    /// Sorted small slice of exact byte entries (`<= 3`).
    pub(crate) entries: Box<[SmallTextEntry]>,
}

/// Boxed payload for `TextTrie::Hash` (keeps `TextTrie` 24 bytes and `TrieNode` compact).
#[derive(Clone, Debug)]
pub(crate) struct TextHashData {
    /// Minimum byte length across all keys in `map`.
    pub(crate) min_len: usize,
    /// Maximum byte length across all keys in `map`.
    pub(crate) max_len: usize,
    /// Bitmask of valid byte lengths (`< 64`).
    pub(crate) len_mask: u64,
    /// 128-bit ASCII first-byte filter mask.
    pub(crate) first_byte: [u64; 2],
    /// 128-bit ASCII last-byte filter mask.
    pub(crate) last_byte: [u64; 2],
    /// Exact byte-slice to child `TrieId` hash table.
    pub(crate) map: FxHashMap<Box<[u8]>, TrieId>,
    /// Union of clause ordinals reachable through non-wildcard branches of this table.
    pub(crate) branch_clauses: ClauseSet,
}

/// Fast byte-slice to `TrieId` lookup with length, exact-length bitmask, and ASCII edge-byte pre-filters.
#[derive(Clone, Debug)]
pub(crate) enum TextTrie {
    /// No literal branches.
    Empty,
    /// Single exact byte-slice branch stored inline.
    One {
        /// Leading byte of `word` (or `0` for empty).
        first_byte: u8,
        /// Exact byte length of `word`.
        len: u16,
        /// Target child trie node.
        id: TrieId,
        /// Exact matched byte slice.
        word: Box<[u8]>,
    },
    /// Up to 3 short branches checked linearly with pre-filter masks.
    Small(Box<SmallTextData>),
    /// General hash map with length and ASCII edge-byte pre-filters.
    Hash(Box<TextHashData>),
}

/// Boxed dense lookup table for `KindLut::Table` (keeps `KindLut` 16 bytes).
#[derive(Clone, Debug)]
pub(crate) struct KindLutTable {
    /// Dense map from `kind_code` to index into `slots` (`u16::MAX` = absent).
    pub(crate) kind_to_slot: Box<[u16]>,
    /// Compact array of target child `TrieId`s indexed by `kind_to_slot`.
    pub(crate) slots: Box<[TrieId]>,
    /// Union of clause ordinals reachable through non-wildcard branches of this table.
    pub(crate) branch_clauses: ClauseSet,
}

/// Compact `u16 -> TrieId` dispatch table (inline 0/1/2 entries, boxed dense LUT for `>= 3`).
#[derive(Clone, Debug)]
pub(crate) enum KindLut {
    /// No kind transitions.
    Empty,
    /// Single kind transition stored inline.
    One(u16, TrieId),
    /// Two kind transitions stored inline.
    Two(u16, TrieId, u16, TrieId),
    /// Dense lookup table supporting up to `u16::MAX` distinct kind buckets.
    Table(Box<KindLutTable>),
}

/// Which byte bound of the current node's span is compared in `SplitKey::FactCmpSpan`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum TrieSpanBound {
    /// Inclusive start byte offset of the node span.
    Start,
    /// Exclusive end byte offset of the node span.
    End,
}

/// Boxed ASCII first-byte jump table for `SplitKey::FirstByte` (keeps `SplitKey` compact).
#[derive(Clone, Debug)]
pub(crate) struct FirstByteSplit {
    /// 128-entry ASCII byte to bucket index table (`u8::MAX` = absent).
    pub(crate) lut: [u8; 128],
    /// Bucket target `TrieId`s indexed by `lut`.
    pub(crate) buckets: Box<[TrieId]>,
    /// Target `TrieId` for non-ASCII leading bytes.
    pub(crate) non_ascii: TrieId,
    /// Union of clause ordinals reachable through non-wildcard branches of this split.
    pub(crate) branch_clauses: ClauseSet,
}

/// Boxed payload for `SplitKey::ScopedGuards` (1-cycle bitwise check against `input.active_guards`).
#[derive(Clone, Debug)]
pub(crate) struct ScopedGuardsSplit {
    /// Required active scoped-guard bits (`(active_guards & req) == req`).
    pub(crate) req: u64,
    /// Forbidden active scoped-guard bits (`(active_guards & forbid) == 0`).
    pub(crate) forbid: u64,
    /// Target child trie node when the active scoped guards satisfy `(req, forbid)`.
    pub(crate) next: TrieId,
}

/// Boxed payload for `SplitKey::FactRegex` (same-node borrowed-text fact regex/affix predicate).
#[derive(Clone, Debug)]
pub(crate) struct FactRegexSplit {
    /// Borrowed textual syntax property queried via `with_fact_bytes`.
    pub(crate) property: SyntaxProperty,
    /// Compiled regex or affix matcher evaluated against the borrowed fact bytes.
    pub(crate) regex: CompiledRegex,
    /// `Flag::Raised` for `Comparison::Matches`, `Flag::Lowered` for `Comparison::Excludes`.
    pub(crate) expect_match: Flag,
    /// Target child trie node when the fact is present and satisfies `expect_match`.
    pub(crate) next: TrieId,
}

/// Boxed payload for `SplitKey::TextRegex` (same-node source-text regex/affix predicate).
#[derive(Clone, Debug)]
pub(crate) struct TextRegexSplit {
    /// Compiled regex or affix matcher evaluated against the node's source bytes.
    pub(crate) regex: CompiledRegex,
    /// `Flag::Raised` for positive `matches`, `Flag::Lowered` for negative `excludes`.
    pub(crate) expect_match: Flag,
    /// Target child trie node when the source text satisfies `expect_match`.
    pub(crate) next: TrieId,
}

/// Optional borrowed-text fact predicate tested on each matching direct child in `TrieNode::ChildFactScan`.
#[derive(Clone, Debug)]
pub(crate) enum ChildScanFact {
    /// No fact predicate; only the child's syntax kind is checked.
    Any,
    /// Single borrowed-text fact predicate evaluated via `with_fact_bytes` + `check_fact_test_bytes`.
    Borrowed(Box<CompiledFactTest>),
}

/// Boxed payload for `TrieNode::ChildFactScan` (closed direct-child existence/absence scan).
#[derive(Clone, Debug)]
pub(crate) struct ChildFactScanData {
    /// Syntax kind filter applied to each direct child node.
    pub(crate) kinds: KindFilter,
    /// Optional single borrowed-text fact predicate tested on matching children.
    pub(crate) fact: ChildScanFact,
    /// `Flag::Raised` for `Seal::Exists`, `Flag::Lowered` for `Seal::Absent` / `Seal::Count(0)`.
    pub(crate) expect_exists: Flag,
    /// Target child trie node when the direct-child scan satisfies `expect_exists`.
    pub(crate) next: TrieId,
    /// Unconditional wildcard trie node.
    pub(crate) wildcard: TrieId,
}

/// Same-node single-key discriminator behind `TrieNode::Split`.
#[derive(Clone, Debug)]
pub(crate) enum SplitKey {
    /// Branch on the node's operator tag kind.
    Tag(KindLut),
    /// Branch on the node's exact source text.
    Text(TextTrie),
    /// Branch on the node's `StaticName` fact.
    StaticName(TextTrie),
    /// Branch on the node's `QualifiedName` fact.
    QualifiedName(TextTrie),
    /// Branch on the 4-variant closed `BindingState` enum.
    BindingState(Box<[TrieId; 4]>),
    /// Branch on the 5-variant closed `BindingAccess` enum.
    BindingAccess(Box<[TrieId; 5]>),
    /// Branch on the node's `BindingKind` fact.
    BindingKind(TextTrie),
    /// Branch on textual `BindingTarget` values via zero-alloc `with_fact_bytes`.
    BindingTargetText(TextTrie),
    /// Branch on `BindingTarget` values including item-form `"string"`/`"template"` keys.
    BindingTarget(TextTrie),
    /// Branch on the node's operator spelling text.
    Op(TextTrie),
    /// Branch on the immediate parent's kind code.
    ParentKind(KindLut),
    /// Branch on the leading byte of the node's source text.
    FirstByte(Box<FirstByteSplit>),
    /// Guard requiring `byte` to appear somewhere in the node's source text.
    HasByte {
        /// Required byte value.
        byte: u8,
        /// Target child trie node when `byte` is present.
        next: TrieId,
    },
    /// Guard requiring a numeric provider fact to equal `0`.
    FactZero {
        /// Provider fact property to inspect.
        property: SyntaxProperty,
        /// Target child trie node when the fact equals `0`.
        next: TrieId,
    },
    /// Guard comparing a numeric provider fact against the node's own span bound.
    FactCmpSpan {
        /// Provider fact property to inspect.
        property: SyntaxProperty,
        /// Comparison operator.
        op: Comparison,
        /// Span bound (`Start` or `End`) to compare against.
        bound: TrieSpanBound,
        /// Target child trie node when the comparison holds.
        next: TrieId,
    },
    /// Guard checking whether the node has at least one outgoing semantic edge.
    HasSemanticEdge {
        /// Semantic edge kind to test.
        edge: SemanticEdge,
        /// Target child trie node when the edge is present.
        next: TrieId,
    },
    /// Guard requiring the node's exact source text to be absent from `excluded`.
    NotInText {
        /// Excluded exact byte slices (any hit rejects this branch).
        excluded: TextTrie,
        /// Target child trie node when source text is not excluded.
        next: TrieId,
    },
    /// Guard requiring the node's `StaticName` fact to be present and absent from `excluded`.
    NotInStaticName {
        /// Excluded exact byte slices (any hit rejects this branch).
        excluded: TextTrie,
        /// Target child trie node when `StaticName` is present and not excluded.
        next: TrieId,
    },
    /// Guard requiring the node's `StringDecoded` fact to be present and absent from `excluded`.
    NotInStringDecoded {
        /// Excluded exact byte slices (any hit rejects this branch).
        excluded: TextTrie,
        /// Target child trie node when `StringDecoded` is present and not excluded.
        next: TrieId,
    },
    /// Guard matching or excluding a regex/affix against a borrowed textual syntax fact.
    FactRegex(Box<FactRegexSplit>),
    /// Guard matching or excluding a regex/affix against the node's source text.
    TextRegex(Box<TextRegexSplit>),
    /// Guard checking hoisted scoped-ancestor guard bitmasks against `active_guards`.
    ScopedGuards(Box<ScopedGuardsSplit>),
}

/// One node stored contiguously inside `DirectProgram::trie_arena` (zero `Box<GuardedTrie>` hops).
#[derive(Clone, Debug)]
pub(crate) enum TrieNode {
    /// Fast-path leaf containing exactly one clause that still runs `matcher::match_root`.
    SingleLeaf {
        /// Zero-based clause ordinal.
        cid: u16,
        /// Admitted-mask word index (`cid >> 6`).
        word: u16,
        /// Admitted-mask bit (`1 << (cid & 63)`).
        bit: u64,
        /// Inline fast-gate pre-check.
        gate: ClauseFastGate,
    },
    /// 100% DAG-proven single-clause leaf emitting straight into `MatchedHits` (zero `matcher` call).
    DirectLeaf(DirectLeafData),
    /// Prefix-proven single-clause leaf handing off pre-seeded registers to `matcher` at `resume_pc`.
    ResumeLeaf(ResumeLeafData),
    /// Leaf activating a packed bitset of candidate clauses with optional direct/resume overrides.
    Leaf(MultiLeafData),
    /// Same-node predicate branch with wildcard subtree.
    Split {
        /// Discriminator tested on the active node.
        key: SplitKey,
        /// Unconditional wildcard trie node.
        wildcard: TrieId,
    },
    /// Named AST field transition branching on child kind, presence, and multiplicity.
    Field {
        /// Field code to inspect on the active node.
        field: FieldCode,
        /// Specific child kind transitions.
        by_kind: KindLut,
        /// Transition taken for any child kind when present.
        any_kind: TrieId,
        /// Transition taken when the field is absent.
        absent: TrieId,
        /// Transition taken when the field has multiple children.
        multi_only: TrieId,
        /// Unconditional wildcard trie node.
        wildcard: TrieId,
        /// Raised iff a descendant `DirectLeaf`/`ResumeLeaf`/`Leaf` captures or resumes on this field.
        stream_children: Flag,
    },
    /// Unfielded direct-child kind presence transition.
    ChildKind {
        /// Direct child kind transitions.
        by_kind: KindLut,
        /// Unconditional wildcard trie node.
        wildcard: TrieId,
    },
    /// Closed direct-child existence/absence scan on kind + optional borrowed-text fact.
    ChildFactScan(Box<ChildFactScanData>),
    /// Upward parent transition (`steps` hops above the active node).
    Parent {
        /// Number of parent hops (`1` = immediate parent).
        steps: u8,
        /// Target ancestor kind transitions.
        by_kind: KindLut,
        /// Unconditional wildcard trie node.
        wildcard: TrieId,
    },
    /// Restore the active cursor back to the root node before continuing at `next`.
    ResetToRoot {
        /// Continuation trie node evaluated against the root node.
        next: TrieId,
    },
}
