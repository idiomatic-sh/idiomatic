//! Passive intermediate work data for pack compilation (zero inherent impls, zero dependencies).

use super::service::dag_ir::ClauseIr;
use crate::direct_match::concepts::vm_ir::ops::VmOp;
use crate::direct_match::concepts::vm_ir::schema::{
    CompiledJoinTest, CompiledRegex, EdgeId, RequiredNeedle, TrieId,
};
use crate::direct_match::concepts::vm_ir::trie::{ClauseSet, SpanBound, TrieNode};
use crate::direct_match::schema::internal::{
    BaseAdmitState, CompiledShape, FileGuardGroup, MaxByteOffset, ScreenId,
};
use crate::direct_match::schema::{CompiledClause, RuleOrdinal};
use regex_syntax::hir::ClassUnicode;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{Count, FieldCode, Flag, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::Comparison;
use ryo_relations::description::types::{
    BindingTargetSource, MultiValuedFields, ProviderCapabilities,
};
use std::collections::{BTreeMap, BTreeSet};

/// Compiler-local intermediate types used by clause, shape, edge, and pushdown passes.
pub(super) mod local;

pub(super) use self::local::{
    FieldBindNode, LeafBindingRecord, LeafEntryBinding, NO_FIELD_BIND, TrieAscent,
};

/// Boxed UTF-8 text wrapper used for compiler screening and comment directives.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CompilerText(
    /// Underlying boxed string slice.
    pub(super) Box<str>,
);

/// Borrowed UTF-8 string slice wrapper passed between compiler helpers.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CompilerStr<'a>(
    /// Underlying string slice.
    pub(super) &'a str,
);

/// Borrowed byte slice wrapper passed between compiler screening helpers.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ByteSliceRef<'a>(
    /// Underlying byte slice.
    pub(super) &'a [u8],
);

/// Owned boxed byte slice wrapper for screening needles and words.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct ByteBox(
    /// Underlying boxed byte slice.
    pub(super) Box<[u8]>,
);

/// Borrowed slice of boxed byte words.
#[repr(transparent)]
#[derive(Clone, Copy, Debug)]
pub(super) struct WordSlice<'a>(
    /// Underlying slice of boxed byte words.
    pub(super) &'a [Box<[u8]>],
);

/// 128-bit ASCII first-byte acceptance mask stored as two 64-bit words.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FirstByteMask(
    /// Low (0..64) and high (64..128) ASCII bitmask words.
    pub(super) [u64; 2],
);

/// Numeric key wrapping a syntax kind code or fast-gate score.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct KindCodeKey(
    /// Underlying 16-bit kind or score value.
    pub(super) u16,
);

/// Single byte value wrapper used in rarity and trie-byte APIs.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct CompilerByte(
    /// Underlying byte value.
    pub(super) u8,
);

/// Heuristic rarity score for a byte (higher means rarer in source text).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct RarityScore(
    /// Underlying rarity rank.
    pub(super) u8,
);

/// Bitmask tracking which dispatch-trie split dimensions have been used.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TrieMask(
    /// Bitset of `USED_*` constants.
    pub(super) u32,
);

/// Current nesting depth during recursive dispatch-trie construction.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct TrieDepth(
    /// Depth counter.
    pub(super) u8,
);

/// Virtual machine register index.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct VmReg(
    /// Register slot number.
    pub(super) u8,
);

/// Priority rank ordering fact tests during VM emission.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct FactRank(
    /// Lower values execute earlier.
    pub(super) u8,
);

/// Small discrete cost or priority bucket.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct CostBucket(
    /// Bucket ordinal.
    pub(super) u8,
);

/// Primary clause ordering tier used when laying out compiled clauses.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct PrimaryTier(
    /// Tier ordinal.
    pub(super) u8,
);

/// Compact 16-bit clause identifier stored in dispatch-trie entries.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ClauseU16(
    /// Underlying 16-bit clause index.
    pub(super) u16,
);

/// Optional pack-wide suppression comment grammar specification.
pub(super) enum CommentSpec {
    /// No suppression comment grammar has been registered.
    Absent,
    /// Suppression comment directive and entry patterns.
    Defined {
        /// Regex pattern matching directive comments.
        directive: CompilerText,
        /// Regex pattern matching individual rule entries inside a directive.
        entry: CompilerText,
    },
}

/// Deduplicated file-level regex screening specification.
#[derive(PartialEq, Eq)]
pub(super) enum RegexScreenSpec {
    /// Raw regex pattern evaluated against file bytes.
    Pattern(CompilerText),
    /// Case-insensitive ASCII alternation over literal words.
    CiAscii(Box<[ByteBox]>),
    /// Case-insensitive ASCII alternation that also admits escaped forms.
    CiAsciiEscape(Box<[ByteBox]>),
    /// Minimum line-length pre-screen threshold.
    MinLineLen(Count),
}

/// O(1) hash-indexed literal screening needle table (passive data container).
pub(super) struct NeedleInterner {
    /// Interned needles in insertion order.
    pub(super) items: Vec<ByteBox>,
    /// Lookup index mapping needle bytes to interned `ScreenId`.
    pub(super) index: FxHashMap<Box<[u8]>, ScreenId>,
}

/// Mutable pack-wide interning tables shared while compiling all clauses.
pub(super) struct PackState {
    /// Immutable target provider capability contract validated during compilation.
    pub(super) capabilities: ProviderCapabilities,
    /// Interned literal screening needles.
    pub(super) needles: NeedleInterner,
    /// Interned regex screening specs.
    pub(super) regexes: Vec<RegexScreenSpec>,
    /// Shared suppression comment specification.
    pub(super) comment_spec: CommentSpec,
    /// Monotonic edge identifier allocator.
    pub(super) next_edge: EdgeId,
    /// Pack-wide deduplicated table of hoisted closed ancestor guards.
    pub(super) scoped_guards: super::service::scoped_guards::ScopedGuardTable,
}

/// Capability domain of a bound capture slot for compile-time property validation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SlotCapabilityDomain {
    /// Bound strictly to AST nodes (or file/line); validated against `supported_properties`.
    Node,
    /// Bound strictly to lexical tokens; validated against `token_properties`.
    Token,
    /// Bound to mixed `MatchElement::Element`; validated against both masks.
    Mixed,
}

/// Per-clause mutable context threaded through structural shape lowering.
pub(super) struct ShapeCtx<'a> {
    /// Pack-wide interning state.
    pub(super) pack: &'a mut PackState,
    /// Bitmask of grammar kinds that correspond strictly to syntax nodes.
    pub(super) node_kinds: KindMask,
    /// Element capability domain for every capture slot bound in the clause shape tree.
    pub(super) slot_domains: BTreeMap<Count, SlotCapabilityDomain>,
    /// Running exclusive upper bound on observed syntax kind codes.
    pub(super) max_kind: Count,
    /// Whether the clause requires token stream materialization.
    pub(super) needs_tokens: Flag,
    /// Whether the clause requires control-flow graph construction.
    pub(super) needs_cfg: Flag,
    /// Required literal screening disjunction groups collected for the clause.
    pub(super) literal_groups: Vec<Box<[ScreenId]>>,
    /// Required regex screening identifiers collected for the clause.
    pub(super) regex_ids: Vec<ScreenId>,
    /// Whether the clause reads field-index properties.
    pub(super) uses_index: Flag,
    /// Whether the clause contains window or file-streaming conditions.
    pub(super) has_window: Flag,
    /// Whether the clause requires ancestor-chain capture for ancestor counts.
    pub(super) needs_anc_capture: Flag,
    /// Key-only `EdgeKey::Equal.sibling` slots not referenced outside their own key edge.
    pub(super) key_only_slots: FxHashSet<Count>,
}

/// Key identifying a pushable comparison between a root fact and a span bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct FactSpanCmpKey {
    /// Root syntax fact property being compared.
    pub(super) property: SyntaxProperty,
    /// Comparison operator.
    pub(super) op: Comparison,
    /// Span bound compared against the fact.
    pub(super) bound: SpanBound,
}

/// Optional root fact-vs-span comparison extracted for trie splitting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RootFactSpanCmp {
    /// No eligible root fact-vs-span comparison was found.
    Absent,
    /// Extracted root fact-vs-span comparison key.
    Found(FactSpanCmpKey),
}

/// Intermediate compiled clause paired with its lowered root shape and metadata.
pub(super) struct DraftClause {
    /// Partially populated compiled clause before VM emission.
    pub(super) clause: CompiledClause,
    /// Lowered root structural shape.
    pub(super) root: CompiledShape,
    /// Maximum root end byte offset, if bounded.
    pub(super) max_end: MaxByteOffset,
    /// Extracted root fact-vs-span comparison, if any.
    pub(super) root_fact_cmp_span: RootFactSpanCmp,
}

/// Deterministic primary sort key ordering draft clauses before ID assignment.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct PrimarySortKey {
    /// Clause classification tier.
    pub(super) tier: PrimaryTier,
    /// Primary anchor kind code.
    pub(super) kind: KindCodeKey,
    /// Owning rule ordinal.
    pub(super) rule: RuleOrdinal,
    /// Clause index within its owning rule.
    pub(super) clause_in_rule: Count,
}

/// Root token requirement flag paired with the derived root first-byte mask.
pub(super) struct NeedlesAndMask {
    /// Whether the root shape itself requires token matching.
    pub(super) root_needs_tokens: Flag,
    /// Derived ASCII first-byte mask for the root shape.
    pub(super) first_byte: FirstByteMask,
}

/// Compiled file-guard groups and initial clause admission bitsets.
pub(super) struct AdmitTables {
    /// Deduplicated file-level guard groups.
    pub(super) file_guard_groups: Box<[FileGuardGroup]>,
    /// Base admission masks before file-specific screening runs.
    pub(super) base_admit: BaseAdmitState,
}

/// Pair of rare needle bytes selected for a clause's pre-matcher fast gate.
#[derive(Clone, Copy)]
pub(super) struct NeedleBytes {
    /// Primary required byte (0 if absent).
    pub(super) first: CompilerByte,
    /// Optional alternate byte forming a 2-byte cover (0 if single byte).
    pub(super) second: CompilerByte,
}

/// Quality rank of a candidate fast-gate needle byte pair.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct NeedlePairRank {
    /// Cover kind (2 for single byte, 1 for 2-byte cover, 0 for none).
    pub(super) kind: CostBucket,
    /// Combined rarity score of the chosen bytes.
    pub(super) score: KindCodeKey,
}

/// Result of searching for a 1- or 2-byte fast-gate needle cover.
#[derive(Clone, Copy)]
pub(super) enum NeedlePairChoice {
    /// No valid byte cover could be derived.
    Absent,
    /// Best byte cover and its rank.
    Pair {
        /// Selected needle bytes.
        bytes: NeedleBytes,
        /// Quality rank of the cover.
        rank: NeedlePairRank,
    },
}

/// Optional borrowed Unicode character class extracted from regex HIR.
pub(super) enum UnicodeClass<'a> {
    /// HIR node is not a Unicode character class.
    Absent,
    /// Extracted Unicode character class.
    Found(&'a ClassUnicode),
}

/// Optional list of case-insensitive ASCII words extracted from regex HIR.
pub(super) enum CiAsciiWords {
    /// Regex is not a simple case-insensitive ASCII word alternation.
    Absent,
    /// Lowercased ASCII words matched by the regex.
    Words(Vec<ByteBox>),
}

/// Result of computing the first-byte mask of a regex HIR subexpression.
pub(super) enum FirstByteStep {
    /// Subexpression can start with arbitrary bytes (including non-ASCII).
    Unbounded,
    /// Exact ASCII first-byte mask and nullability flag.
    Exact {
        /// Allowed ASCII starting bytes.
        mask: FirstByteMask,
        /// Whether the subexpression can match the empty string.
        nullable: Flag,
    },
}

/// Mapping from an uncompacted screening ID to its compacted output ID.
#[derive(Clone, Copy)]
pub(super) enum ScreenRemap {
    /// Screening entry was pruned as unused.
    Unmapped,
    /// Compacted screening identifier.
    Mapped(ScreenId),
}

/// Heuristic quality score used to select the best literal screening groups.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct GroupScore {
    /// Minimum literal length across the group.
    pub(super) min_len: Count,
    /// Structural bonus for single-literal or high-selectivity groups.
    pub(super) bonus: Count,
    /// Minimum byte rarity score across the group.
    pub(super) min_rarity: RarityScore,
    /// Inverted group cardinality favoring fewer alternatives.
    pub(super) inv_count: Count,
}

/// Literal bytes paired with their interned screening identifier during chunking.
#[derive(Clone, Copy)]
pub(super) struct ChunkItem<'a> {
    /// Borrowed literal bytes.
    pub(super) bytes: ByteSliceRef<'a>,
    /// Interned screening identifier.
    pub(super) id: ScreenId,
}

/// Completed per-kind dispatch tries and exact leaf field-binding tables.
pub(super) struct BuiltTries {
    /// Flat arena of dispatch-trie nodes.
    pub(super) arena: Vec<TrieNode>,
    /// Live clause bitset at each trie node.
    pub(super) node_live: Vec<ClauseSet>,
    /// Root trie node per syntax kind.
    pub(super) kind_tries: Box<[TrieId]>,
    /// Root trie node per excluded syntax kind.
    pub(super) exclude_kind_tries: Box<[TrieId]>,
    /// Per-clause flag indicating text/op was fully indexed in the trie.
    pub(super) fully_text_indexed: Box<[Flag]>,
    /// Parent-linked pool of entered `DagFieldRef` trail bindings.
    pub(super) field_bindings: Vec<FieldBindNode>,
    /// Per-leaf exact `(cid, consumed_fields, field_bind_head)` records for direct `DirectLeaf`/`ResumeLeaf` emission.
    pub(super) leaf_bindings: Vec<LeafBindingRecord>,
}

/// Active clause entry threaded through recursive single-IR dispatch-trie construction.
#[derive(Clone, Copy)]
pub(super) struct Entry<'a> {
    /// Compact 16-bit clause identifier.
    pub(super) cid: ClauseU16,
    /// Lowered single-IR clause (`Node` vs `Passthrough`).
    pub(super) ir: &'a ClauseIr,
    /// Original or ascended `CompiledShape` used ONLY for `Passthrough` and `AscendedParent` filter views.
    pub(super) raw_shape: &'a CompiledShape,
    /// Active node index inside `NodeClauseIr::nodes` (`0` = root, `u16::MAX` when `Passthrough`/`AscendedParent`).
    pub(super) node_idx: u16,
    /// Bitmask of unconsumed `DagAtom`s on `node_idx` (`0` when `Passthrough`/`AscendedParent`).
    pub(super) atoms_rem: u64,
    /// Saved root unconsumed `DagAtom` bitmask restored on `ResetToRoot`.
    pub(super) root_atoms_rem: u64,
    /// Bitmask of `NodeClauseIr::nodes` indices (`1..64`) descended along this path.
    pub(super) consumed_fields: u64,
    /// Head index in `TrieBuildState::field_bindings` (`NO_FIELD_BIND` at root).
    pub(super) field_bind_head: u32,
    /// Whether text or operator spelling has been checked along this path.
    pub(super) text_or_op: Flag,
    /// Root fact-vs-span comparison key, if any.
    pub(super) root_fact_cmp_span: RootFactSpanCmp,
}

/// Immutable split-history context passed down during trie construction.
#[derive(Clone, Copy)]
pub(super) struct BuildCtx<'a> {
    /// Current trie depth.
    pub(super) depth: TrieDepth,
    /// Current runtime `DagTrail` length (`1` at root, incremented on `Field`/`Parent`).
    pub(super) trail_len: u8,
    /// Split dimensions already used at the current shape level.
    pub(super) used_mask: TrieMask,
    /// Split dimensions already used at the root shape level.
    pub(super) root_used_mask: TrieMask,
    /// Field codes already split at the current shape level.
    pub(super) used_fields: &'a [FieldCode],
    /// Field codes already split at the root shape level.
    pub(super) root_used_fields: &'a [FieldCode],
    /// Byte offsets already split at the current shape level.
    pub(super) used_bytes: &'a [CompilerByte],
    /// Exclusive upper bound on grammar kind codes.
    pub(super) max_kind: Count,
    /// Mask of node-only grammar kinds.
    pub(super) node_kinds: KindMask,
    /// Multi-valued field contract for forbidding `ResetToRoot` inside repeated field traversals.
    pub(super) multi_valued_fields: &'a MultiValuedFields,
    /// Whether `BindingTarget` values are verbatim single-text names or may include synthetic/multi-valued items.
    pub(super) binding_target_source: BindingTargetSource,
    /// Raised while inside any repeated/multi-valued field descent path from root.
    pub(super) in_multi_field: Flag,
    /// Raised once traversal passed a multi-branch `ChildKind` split (forbids downstream `StreamExists` fields).
    pub(super) after_child_kind: Flag,
    /// Tracks whether traversal has ascended to a parent/ancestor node above root.
    pub(super) ascent: TrieAscent,
}

/// Mutable accumulator populated while constructing all dispatch tries.
pub(super) struct TrieBuildState {
    /// Arena of emitted trie nodes.
    pub(super) arena: Vec<TrieNode>,
    /// Live clause set corresponding to each arena node.
    pub(super) node_live: Vec<ClauseSet>,
    /// Per-clause flag tracking whether every leaf had text/op indexed.
    pub(super) fully_text_indexed: Vec<Flag>,
    /// Per-clause flag recording any leaf without text/op indexing.
    pub(super) non_text_path: Vec<Flag>,
    /// Parent-linked pool of entered `DagFieldRef` trail bindings.
    pub(super) field_bindings: Vec<FieldBindNode>,
    /// Recorded per-leaf field-binding entries for direct `DirectLeaf` / `ResumeLeaf` emission.
    pub(super) leaf_bindings: Vec<LeafBindingRecord>,
    /// Raised when the trie arena exceeds `u32::MAX - 1` representable nodes.
    pub(super) overflow: Flag,
    /// Fail-closed invariant flag raised if any `NodeOnly` entry ever reaches a leaf with unconsumed `DagAtom`s.
    pub(super) unconsumed_atom_bug: Flag,
}

/// Optional borrowed word slice representing a shape's text/op set.
pub(super) enum TextSet<'a> {
    /// Shape does not carry a single finite text/op set.
    Absent,
    /// Borrowed slice of accepted byte words.
    Set(WordSlice<'a>),
}

/// Optional borrowed direct positive parent edge metadata for trie dispatch.
pub(super) enum ParentKinds<'a> {
    /// Shape has no constrained positive parent edge.
    Absent,
    /// Required parent kind codes paired with proof eligibility.
    Edge {
        /// Required parent kind codes.
        kinds: &'a [KindBits],
        /// Raised iff checking `kinds` on the immediate parent implies ALL conditions of the edge.
        fully_proven: Flag,
    },
}

/// Optional borrowed parent kinds paired with the parent edge's target shape.
pub(super) enum ParentTarget<'a> {
    /// Shape has no eligible positive parent edge for ascent.
    Absent,
    /// Parent kind codes and target shape.
    Found {
        /// Allowed parent syntax kinds.
        kinds: &'a [KindBits],
        /// Target shape of the parent edge.
        target: &'a CompiledShape,
    },
}

/// Optional field code selected for the next dispatch-trie split.
#[derive(Clone, Copy)]
pub(super) enum FieldPick {
    /// No field code is eligible for splitting.
    Absent,
    /// Selected field code.
    Field(FieldCode),
}

/// Heuristic score ranking candidate field codes for trie splitting.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct FieldScore {
    /// Whether clauses on this field constrain text/op.
    pub(super) has_text: CostBucket,
    /// Whether clauses on this field constrain tags or first-byte masks.
    pub(super) has_tag_or_fb: CostBucket,
    /// Whether clauses on this field carry nested sub-edges.
    pub(super) has_sub: CostBucket,
    /// Number of active clauses constraining this field.
    pub(super) count: Count,
}

/// Optional specialized regex compiled from an exact pattern optimization.
pub(super) enum ExactRegexPick {
    /// Pattern could not be lowered to a specialized fast matcher.
    Absent,
    /// Specialized fast compiled regex.
    Fast(CompiledRegex),
}

/// Optional dispatch-trie root identifier.
#[derive(Clone, Copy)]
pub(super) enum TrieChoice {
    /// No trie was built for this kind bucket.
    Unbuilt,
    /// Root trie identifier in the arena.
    Built(TrieId),
}

/// Bucket of trie entries grouped by syntax kind code.
pub(super) struct KindBucket<'a> {
    /// Syntax kind code key.
    pub(super) key: KindCodeKey,
    /// Active trie entries anchored on this kind.
    pub(super) entries: Vec<Entry<'a>>,
}

/// Keyed-value split dimension supported by dispatch-trie branch tables.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SplitKind {
    /// Split on node source text.
    Text,
    /// Split on operator spelling.
    Op,
    /// Split on `StaticName` fact.
    StaticName,
    /// Split on `QualifiedName` fact.
    QualifiedName,
    /// Split on `BindingState` fact.
    BindingState,
    /// Split on `BindingAccess` fact.
    BindingAccess,
    /// Split on `BindingKind` fact.
    BindingKind,
    /// Split on `BindingTarget` fact.
    BindingTarget,
}

/// Mutable builder accumulating VM instructions and side tables for one clause.
pub(super) struct VmBuilder {
    /// Emitted VM instructions.
    pub(super) ops: Vec<VmOp>,
    /// Side table of compiled cross-slot join tests.
    pub(super) joins: Vec<CompiledJoinTest>,
    /// Side table of required needle groups.
    pub(super) needles: Vec<Box<[RequiredNeedle]>>,
    /// High-water mark of capture slots used by the VM program.
    pub(super) max_slots: Count,
    /// Whether the VM must track full ancestor sets.
    pub(super) track_anc_all: Flag,
    /// Bitmask of slots whose owner context is depended on by downstream tests.
    pub(super) owner_dep_slots: u64,
    /// Mask of node-only grammar kinds.
    pub(super) node_kinds: KindMask,
    /// Capture slots read outside their binding edge (project anchor, conditions, joins, extract columns).
    pub(super) live_slots: BTreeSet<Count>,
}

/// Distinguishes root-level VM emission from nested edge target emission.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum VmRootStep {
    /// Emitting instructions for the clause root shape.
    Root,
    /// Emitting instructions for a nested edge target shape.
    Nested,
}

/// Controls whether a VM sub-emission exports captures or only probes existence.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ExportCaps {
    /// Existence probe only; do not write capture slots.
    Probe,
    /// Export bound captures into the active row.
    Export,
}

/// Token filtering granularity required by a token-axis VM step.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TokenScopeNeed {
    /// Only tokens matching a specific kind filter.
    Filtered,
    /// Only non-trivia significant tokens.
    SignificantOnly,
    /// All tokens including trivia.
    All,
}
