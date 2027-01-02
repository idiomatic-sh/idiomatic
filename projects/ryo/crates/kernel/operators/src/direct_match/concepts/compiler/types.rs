//! Pack-orchestrator work data and stateful builder containers (zero inherent impls).

use crate::direct_match::concepts::binding_root::schema::BindingRootClause;
use crate::direct_match::concepts::compiler_dag_ir::types::OwnerSlotMask;
use crate::direct_match::concepts::compiler_screening::schema::{
    AlwaysAdmitAcc, FileGuardTag, FlatLitSpans, FlatScreenIds, HoistOutcome, NeedleCatalog,
    ScopedGuardCatalog, ShapeScreenBuf, TrieNodeId32,
};
use crate::direct_match::concepts::compiler_screening::types::{
    CommentSpec, FusedWordBuf, NodeExtract, RegexScreenSpec, WordRun,
};
use crate::direct_match::concepts::compiler_shape::types::{
    ByteBox, CompilerString, KindCodeKey, PrimaryTier, RootFactSpanCmp, SlotBitMask,
    SlotCapabilityDomain,
};
use crate::direct_match::concepts::compiler_trie::schema::{
    BuiltTries, FieldBindNode, LeafBindingRecord,
};
use crate::direct_match::concepts::program_ir::schema::{
    AncCountQuery, CompiledEdge, CompiledShape, FlatLitClause, FlatRegexClause, MaxByteOffset,
    RegexPatternKey, TrieWordMask,
};
use crate::direct_match::concepts::screen_ir::schema::{LiteralChunk, LiteralLane, ScreenId};
use crate::direct_match::concepts::vm_fused::schema::{ExcludeGroupSlot, PrefixByte, TrieNodeIdx};
use crate::direct_match::concepts::vm_ir::schema::{
    ClauseFastGate, ClauseId, CompiledJoinTest, CompiledNeedle, CompiledRegex, EdgeId,
    RequiredAdjacentToken, RequiredNeedle, TrieId,
};
use crate::direct_match::concepts::vm_ops::schema::VmTupleCol;
use crate::direct_match::concepts::vm_search::schema::CompiledByteRegex;
use crate::direct_match::concepts::vm_trie::schema::{ClauseSet, TrieNode};
use crate::direct_match::schema::{
    ClauseOwner, CompiledClause, CompiledCondition, CompiledOrGroup, ProgramProfile, RuleOrdinal,
};
use regex_syntax::hir::Hir;
use regex_syntax::hir::literal::Seq;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{Count, Flag, KindBits};
use ryo_plan::pattern_plan::types::{MatchValue, Series};
use ryo_relations::description::types::ProviderCapabilities;
use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, BTreeSet};

/// Pack-local cache deduplicating compiled byte and specialized regexes across clauses.
pub(super) struct PackRegexCache {
    /// Cached lowered `CompiledRegex` keyed by exact pattern source.
    pub(super) compiled: FxHashMap<RegexPatternKey, CompiledRegex>,
    /// Cached raw `CompiledByteRegex` keyed by exact pattern source (`O(1)` `Arc` clone).
    pub(super) raw: FxHashMap<RegexPatternKey, CompiledByteRegex>,
}

/// Cohesive mutable inputs for pack-level regex screen compilation and unscreened-pack pruning.
pub(super) struct PackPruneMut<'a> {
    /// Draft clauses whose redundant screens may be pruned.
    pub(super) drafts: &'a mut [DraftClause],
    /// Pack-local compiled regex deduplication cache.
    pub(super) regex_cache: &'a mut PackRegexCache,
}

/// Monotonic pack-wide edge identifier allocator and shared regex cache across compilation lanes.
pub(super) struct PackIdAllocator {
    /// Next non-zero pack-wide edge identifier to dispense.
    pub(super) next_edge: EdgeId,
    /// Pack-wide compiled regex deduplication cache shared across primary and token lanes.
    pub(super) regex_cache: PackRegexCache,
}

/// Cohesive mutable compilation environment bundling pack interning state and shared edge ID allocator.
pub(super) struct ClauseCompileEnv<'a> {
    /// Pack-wide interning and capability state for the active compilation lane.
    pub(super) pack: &'a mut PackState,
    /// Pack-root monotonic edge identifier allocator shared across main and dedicated token lanes.
    pub(super) ids: &'a mut PackIdAllocator,
}

/// Mutable pack-wide interning tables shared while compiling all clauses.
pub(super) struct PackState {
    /// Immutable target provider capability contract validated during compilation.
    pub(super) capabilities: ProviderCapabilities,
    /// Interned literal screening needles.
    pub(super) needles: NeedleCatalog,
    /// Interned regex screening specs.
    pub(super) regexes: Vec<RegexScreenSpec>,
    /// Shared suppression comment specification.
    pub(super) comment_spec: CommentSpec,
    /// Pack-wide deduplicated catalog of hoisted closed ancestor guards.
    pub(super) scoped_guards: ScopedGuardCatalog,
}

/// Per-clause mutable context threaded through structural shape lowering.
pub(super) struct ShapeCtx<'a> {
    /// Pack-wide interning state.
    pub(super) pack: &'a mut PackState,
    /// Shared pack-wide monotonic edge identifier allocator.
    pub(super) ids: &'a mut PackIdAllocator,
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
    /// Parent-linked pool of entered `DagFieldEdge` trail bindings.
    pub(super) field_bindings: Vec<FieldBindNode>,
    /// Recorded per-leaf field-binding entries for direct `DirectLeaf` / `ResumeLeaf` emission.
    pub(super) leaf_bindings: Vec<LeafBindingRecord>,
    /// Raised when the trie arena exceeds `u32::MAX - 1` representable nodes.
    pub(super) overflow: Flag,
    /// Fail-closed invariant flag raised if any `NodeOnly` entry ever reaches a leaf with unconsumed `DagAtom`s.
    pub(super) unconsumed_atom_bug: Flag,
}

/// Signed 64-bit integer value compared against numeric syntax facts.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FactInt(
    /// Underlying signed 64-bit comparison constant.
    pub(super) i64,
);

/// Reusable parser building inline VM tuple-check column descriptors.
pub(super) struct TupleColParser {
    /// Reusable column descriptor scratch buffer.
    pub(super) cols: Vec<VmTupleCol>,
}

/// Worklist item for iterative slot collection over `MatchValue` and `Series` trees.
pub(super) enum ValueOrSeries<'a> {
    /// Inspect a `MatchValue` node.
    Value(&'a MatchValue),
    /// Inspect a window `Series` node.
    Series(&'a Series),
}

/// Stateful collector gathering all live exported capture slots for a clause.
pub(super) struct LiveSlotCollector<'a> {
    /// Reusable DFS stack over `MatchValue`/`Series` trees.
    pub(super) stack: Vec<ValueOrSeries<'a>>,
    /// Accumulated live capture slot ordinals.
    pub(super) live: BTreeSet<Count>,
}

/// Stateful collector computing the bitmask of slots whose owning node must be retained.
pub(super) struct OwnerDepCollector<'a> {
    /// Reusable DFS stack over `MatchValue` expression trees.
    pub(super) stack: Vec<&'a MatchValue>,
    /// Bitmask of owner-dependent slot indices `< 64`.
    pub(super) mask: OwnerSlotMask,
}

/// Per-rule profile flags tracking unscreened, token-root, unkeyed-sibling, descendant, or CFG clauses.
pub(super) struct RuleProfileTrack {
    /// Raised if at least one clause in this rule has no pre-parse or file screens.
    pub(super) unscreened: Flag,
    /// Raised if at least one clause in this rule is anchored on a non-node root.
    pub(super) token_root: Flag,
    /// Raised if at least one clause in this rule contains an unkeyed range-sibling edge.
    pub(super) unkeyed_sibling: Flag,
    /// Raised if at least one clause in this rule contains a descendant edge.
    pub(super) descendant: Flag,
    /// Raised if at least one clause in this rule requires CFG analysis.
    pub(super) cfg: Flag,
}

/// Stateful profile accumulator with a reusable edge traversal stack.
pub(super) struct ProfileBuilder<'a> {
    /// Pack-level aggregate profile being populated.
    pub(super) prof: ProgramProfile,
    /// Per-rule profile trackers indexed by rule ordinal.
    pub(super) rule_tracks: Vec<RuleProfileTrack>,
    /// Clause-to-rule ownership table.
    pub(super) owners: Vec<ClauseOwner>,
    /// Reusable edge-slice traversal stack.
    pub(super) edge_stack: Vec<&'a [CompiledEdge]>,
}

/// Accumulator for required non-root node and token syntax kinds across a clause shape.
pub(super) struct RequiredKindCollector {
    /// Bitmask of single required node kinds.
    pub(super) node_mask: KindMask,
    /// Whether `node_mask` contains at least one kind.
    pub(super) node_mask_any: Flag,
    /// Bitmask of single required token kinds.
    pub(super) token_mask: KindMask,
    /// Whether `token_mask` contains at least one kind.
    pub(super) token_mask_any: Flag,
    /// Multi-kind required node disjunctions.
    pub(super) nodes: Vec<Box<[KindBits]>>,
    /// Multi-kind required token disjunctions.
    pub(super) tokens: Vec<Box<[KindBits]>>,
    /// Required adjacent duplicate token kind, if any.
    pub(super) adj_tok: RequiredAdjacentToken,
}

/// Stateful visitor recording required node and token syntax kinds without per-node linear scans.
pub(super) struct ReqKindVisitor<'a, 'b> {
    /// Grammar node-only kind mask.
    pub(super) node_kinds: KindMask,
    /// Deduplication set for multi-kind required node disjunctions.
    pub(super) seen_nodes: FxHashSet<&'a [KindBits]>,
    /// Deduplication set for multi-kind required token disjunctions.
    pub(super) seen_tokens: FxHashSet<&'a [KindBits]>,
    /// Output accumulator.
    pub(super) out: &'b mut RequiredKindCollector,
}

/// Positive conjunctive semantic facts observed on one node or capture slot.
#[derive(Clone, Copy)]
pub(super) struct NodeSemanticFlags {
    /// `BindingReads == 0` observed.
    pub(super) reads_zero: Flag,
    /// `BindingReads == 1` observed.
    pub(super) reads_one: Flag,
    /// `BindingValueReads == 0` observed.
    pub(super) value_reads_zero: Flag,
    /// `BindingWrites > 0` observed.
    pub(super) writes_pos: Flag,
    /// `BindingState == Unbound` observed.
    pub(super) unbound: Flag,
    /// `BindingState == AlternativeDeclarations` observed.
    pub(super) alt_decl: Flag,
    /// Positive `Navigation::Shadowed` edge observed.
    pub(super) shadowed: Flag,
    /// `FlowReachable == 0` observed.
    pub(super) unreachable_flow: Flag,
    /// `FlowImplicitReturn == 1` observed.
    pub(super) implicit_return: Flag,
}

/// Accumulator tracking condition-level semantic flags alongside same-slot read/write bitmasks.
#[derive(Clone, Copy)]
pub(super) struct ConditionSemanticAcc {
    /// Union of semantic flags observed across inspected conditions.
    pub(super) flags: NodeSemanticFlags,
    /// Bitmask of slots proven to have `BindingReads == 0`.
    pub(super) reads_zero: SlotBitMask,
    /// Bitmask of slots proven to have `BindingWrites > 0`.
    pub(super) writes_pos: SlotBitMask,
}

/// Stateful compiler validating and lowering clause conditions and OR-groups.
pub(super) struct ClauseConditionCompiler<'a> {
    /// Pack-wide interning and capability state.
    pub(super) pack: &'a mut PackState,
    /// Pack-wide compiled regex deduplication cache.
    pub(super) regex_cache: &'a mut PackRegexCache,
    /// Per-clause literal screen groups buffer.
    pub(super) literal_groups: &'a mut Vec<Box<[ScreenId]>>,
    /// First DFS pre-order capability domain per bound slot.
    pub(super) first_domains: FxHashMap<Count, SlotCapabilityDomain>,
    /// Capture slots expanded by multi-row collection properties.
    pub(super) col_slots: BTreeSet<Count>,
    /// Whether any compiled condition or OR-group requires CFG evaluation.
    pub(super) needs_cfg: Flag,
}

/// Mutable pushdown inputs bundled to keep helper arity compact.
pub(super) struct ClausePushdownState<'a> {
    /// Compiled root shape mutated by pushdowns.
    pub(super) root: &'a mut CompiledShape,
    /// Remaining node-level OR-groups.
    pub(super) or_groups: &'a mut Vec<CompiledOrGroup>,
    /// Capture slots expanded by collection properties.
    pub(super) col_slots: &'a BTreeSet<Count>,
    /// Whether the clause uses window operators.
    pub(super) has_window: Flag,
    /// Pack-wide interning tables.
    pub(super) pack: &'a mut PackState,
    /// Literal screening groups collected for the clause.
    pub(super) literal_groups: &'a mut Vec<Box<[ScreenId]>>,
    /// Regex screening IDs collected for the clause.
    pub(super) regex_ids: &'a mut Vec<ScreenId>,
}

/// Pre-scanned clause flags derived from all conditions, OR-groups, and structural edges.
pub(super) struct ClausePreScan {
    /// Whether any condition uses window or file-stream operators.
    pub(super) has_window: Flag,
    /// Whether any condition, join test, or structural edge key reads `MatchProperty::FieldIndex`.
    pub(super) uses_index: Flag,
    /// Sorted capture slots with an observable field ordinal.
    pub(super) indexed_slots: Box<[Count]>,
    /// Deduplicated `(slot, kinds)` queries referenced by `MatchValue::AncestorCount`.
    pub(super) anc_count_queries: Vec<AncCountQuery>,
}

/// Finalizes derived metadata and constructs the [`DraftClause`] output.
pub(super) struct DraftAssembly<'a> {
    /// Pack-wide state mutated during policy compilation.
    pub(super) pack: &'a mut PackState,
    /// Owning rule ordinal.
    pub(super) rule: RuleOrdinal,
    /// Clause ordinal within the owning rule.
    pub(super) clause_in_rule: Count,
    /// Pre-scanned clause flags and ancestor-count slots.
    pub(super) pre: ClausePreScan,
    /// Lowered and pushdown-optimized root shape.
    pub(super) root: CompiledShape,
    /// File-only guard conditions.
    pub(super) file_guards: Vec<CompiledCondition>,
    /// File-only disjunctive OR-groups.
    pub(super) file_or_groups: Vec<CompiledOrGroup>,
    /// Remaining node-level conditions.
    pub(super) cond_list: Vec<CompiledCondition>,
    /// Remaining node-level OR-groups.
    pub(super) or_groups: Vec<CompiledOrGroup>,
    /// Collection-expanded capture slots.
    pub(super) col_slots: BTreeSet<Count>,
    /// Collected literal screening groups.
    pub(super) literal_groups: Vec<Box<[ScreenId]>>,
    /// Collected regex screening identifiers.
    pub(super) regex_ids: Vec<ScreenId>,
    /// Whether the clause requires token materialization.
    pub(super) needs_tokens: Flag,
    /// Whether the clause requires CFG construction.
    pub(super) needs_cfg: Flag,
    /// Whether the clause requires ancestor capture for ancestor counts.
    pub(super) needs_anc_capture: Flag,
    /// Whether any root child target is token-based and navigates siblings.
    pub(super) reuses_root_tokens: Flag,
    /// Extracted root fact-vs-span comparison.
    pub(super) root_fact_cmp_span: RootFactSpanCmp,
    /// Hoisted scoped ancestor guards and detached positive guard targets.
    pub(super) hoisted: HoistOutcome,
}

/// Clause buckets grouped by root element type and root syntax kind.
pub(super) struct KindBuckets {
    /// All node/element clauses indexed by root syntax kind.
    pub(super) by_kind: Vec<Vec<ClauseId>>,
    /// Emit node/element clauses indexed by root syntax kind.
    pub(super) emit_by_kind: Vec<Vec<ClauseId>>,
    /// Exclude node/element clauses indexed by root syntax kind.
    pub(super) exclude_by_kind: Vec<Vec<ClauseId>>,
    /// Exclude clauses indexed by owning rule ordinal.
    pub(super) rule_exclude_clauses: Vec<Vec<ClauseId>>,
    /// Non-flat token-root clauses indexed by root syntax kind.
    pub(super) tok_by_kind: Vec<Vec<ClauseId>>,
    /// Non-flat wildcard token-root clauses.
    pub(super) any_tok: Vec<ClauseId>,
    /// File-element clauses.
    pub(super) file_clauses: Vec<ClauseId>,
    /// Line-element clauses.
    pub(super) line_clauses: Vec<ClauseId>,
    /// Emit clauses routed directly to `SyntaxTreeServicePort::binding_nodes`.
    pub(super) binding_root_clauses: Vec<BindingRootClause>,
    /// Per-clause flag raised for entries in `binding_root_clauses`.
    pub(super) binding_root_flags: Vec<Flag>,
}

/// Flat token-root bucket partitioner indexed by syntax kind.
pub(super) struct FlatTokenBuckets {
    /// Per-kind flat token-root clause buckets.
    pub(super) by_kind: Vec<Vec<ClauseId>>,
    /// Wildcard flat token-root clauses.
    pub(super) any: Vec<ClauseId>,
}

/// Stateful pack compilation driver owning [`PackState`] across clause lowering and screening.
pub(super) struct PackCompiler {
    /// Pack-wide interning and capability state.
    pub(super) st: PackState,
}

/// Mutable patcher stripping text-indexed / DAG-proven fields and updating `SingleLeaf` fast gates.
pub(super) struct FastGatePatcher<'a> {
    /// Per-clause fast gates updated in place.
    pub(super) fast_gates: &'a mut [ClauseFastGate],
    /// Built dispatch tries whose `SingleLeaf` nodes are patched with final fast gates.
    pub(super) built: &'a mut BuiltTries,
}

/// Transparent wrapper for a vector of raw clause indices passed into `build_clause_set`.
#[repr(transparent)]
#[derive(Debug)]
pub(super) struct RawClauseIds(pub(super) Vec<u16>);

/// Borrowed slice of sorted clause indices sharing one 64-clause word.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub(super) struct RawClauseSlice<'a>(pub(super) &'a [u16]);

/// Transparent wrapper for exact-text trie entries passed into `build_text_trie`.
#[repr(transparent)]
#[derive(Debug)]
pub(super) struct TextTrieEntries(pub(super) Vec<(Box<[u8]>, TrieId)>);

/// Transparent wrapper for kind-LUT transition pairs passed into `build_kind_lut`.
#[repr(transparent)]
#[derive(Debug)]
pub(super) struct KindLutPairs(pub(super) Vec<(u16, TrieId)>);

/// Transparent 64-clause word index inside packed clause bitsets.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub(super) struct PackedWordIdx(pub(super) u16);

/// Transparent 64-clause bitmask inside packed clause bitsets.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub(super) struct PackedWordMask(pub(super) u64);

/// Packed word ordinal and 64-clause bitmask produced by `pack_word_group`.
#[derive(Clone, Copy)]
pub(super) struct PackedWord {
    /// 64-clause word index.
    pub(super) word_idx: PackedWordIdx,
    /// Active clause bits within `word_idx`.
    pub(super) mask: PackedWordMask,
}

/// Transparent two-word 128-bit ASCII bitmask.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub(super) struct AsciiMaskWords(pub(super) [u64; 2]);

/// Transparent key byte length accumulator.
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct KeyLen(pub(super) usize);

/// Transparent length bitmask (`< 64` byte lengths).
#[repr(transparent)]
#[derive(Clone, Copy)]
pub(super) struct LenMask(pub(super) u64);

/// Borrowed raw byte slice passed into ASCII edge-mask builders.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub(super) struct EdgeBytes<'a>(pub(super) &'a [u8]);

/// 128-bit ASCII edge-byte filter mask builder.
#[derive(Clone, Copy)]
pub(super) struct AsciiEdgeMask {
    /// Bitmask of observed ASCII byte values (`0..128`).
    pub(super) bits: AsciiMaskWords,
    /// Raised while every recorded key had a non-empty ASCII edge byte.
    pub(super) all_ascii: Flag,
}

/// Mutable accumulator for building `ExactClauseMap` length and ASCII edge-byte masks.
pub(super) struct ExactMapAcc {
    /// Minimum key byte length observed so far.
    pub(super) min_len: KeyLen,
    /// Maximum key byte length observed so far.
    pub(super) max_len: KeyLen,
    /// Bitmask of observed byte lengths `< 64`.
    pub(super) len_mask: LenMask,
    /// 128-bit ASCII first-byte mask builder.
    pub(super) first_byte: AsciiEdgeMask,
    /// 128-bit ASCII last-byte mask builder.
    pub(super) last_byte: AsciiEdgeMask,
    /// Built exact byte-slice map.
    pub(super) map: FxHashMap<ByteBox, Box<[ClauseId]>>,
}

/// Closed lookup result for an outgoing prefix-trie edge.
#[derive(Clone, Copy)]
pub(super) enum EdgeLookup {
    /// Matching edge found targeting this node index.
    Found(TrieNodeIdx),
    /// No outgoing edge exists for the byte.
    Missing,
}

/// Intrusive edge link inside [`PrefixTrieBuilder::edges`].
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PrefixEdgeLink {
    /// End of a node's outgoing edge list.
    End,
    /// Index of the next [`PrefixBuildEdge`] in `PrefixTrieBuilder::edges`.
    Edge(Count),
}

/// One flat outgoing byte transition stored in [`PrefixTrieBuilder::edges`].
#[derive(Clone, Copy)]
pub(super) struct PrefixBuildEdge {
    /// Transition byte.
    pub(super) byte: PrefixByte,
    /// Target trie node index.
    pub(super) target: TrieNodeIdx,
    /// Next sibling edge belonging to the same parent node.
    pub(super) next: PrefixEdgeLink,
}

/// Mutable builder node used only during `build_exclude_prefix_index`.
#[derive(Clone, Copy)]
pub(super) struct PrefixBuildNode {
    /// Head of the intrusive outgoing-edge list in `PrefixTrieBuilder::edges`.
    pub(super) first_edge: PrefixEdgeLink,
    /// Terminal excluded group slot.
    pub(super) group: ExcludeGroupSlot,
}

/// Mutable prefix-trie arena builder used only during `build_exclude_prefix_index`.
pub(super) struct PrefixTrieBuilder {
    /// Builder nodes allocated sequentially starting from root `0`.
    pub(super) nodes: Vec<PrefixBuildNode>,
    /// Flat arena of outgoing byte transitions avoiding per-node map allocations.
    pub(super) edges: Vec<PrefixBuildEdge>,
}

/// Selected non-empty required needle group candidate during fused dispatch synthesis.
pub(super) enum ChosenNeedles<'a> {
    /// No eligible empty-free needle group found yet.
    Absent,
    /// Selected empty-free needle alternatives.
    Chosen(&'a [CompiledNeedle]),
}

/// Active HIR literal extraction sequence state in `extract_hir_needles`.
pub(super) enum ActiveHirSeq {
    /// Ready to advance to the next HIR concatenation part.
    Idle,
    /// Draining extracted literals from an active `Seq`.
    Active(Seq),
}

/// Ownership slot for a pending oriented join test awaiting single-pass attachment.
pub(super) enum PendingJoinSlot {
    /// Live join test awaiting attachment onto its target shape.
    Pending(CompiledJoinTest),
    /// Already attached onto its target shape.
    Attached,
}

/// Provenance of a pending join test (original condition index vs transitive closure).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PendingJoinOrigin {
    /// Derived from `conditions[idx]` (which is dropped only if attachment succeeds).
    Condition(Count),
    /// Derived from equality transitivity closure.
    Transitive,
}

/// Flattened join test entry scheduled for a single-pass `CompiledShape` attachment walk.
pub(super) struct PendingJoinAttach {
    /// Target capture slot receiving `test`.
    pub(super) target_slot: Count,
    /// Stable tie-breaking insertion ordinal.
    pub(super) order: Count,
    /// Provenance of this join test.
    pub(super) origin: PendingJoinOrigin,
    /// Pending or already-attached compiled join test.
    pub(super) slot: PendingJoinSlot,
}

/// Attachment outcome for one condition slot in `push_join_tests`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum JoinAttachOutcome {
    /// Condition remained unattached and must stay in `conditions`.
    Keep,
    /// Condition was attached onto its target `CompiledShape`.
    Attached,
}

/// Cohesive batch of pending oriented join tests and per-condition attachment outcomes.
pub(super) struct PendingJoinBatch {
    /// Pending join tests awaiting single-pass attachment onto `CompiledShape`.
    pub(super) pending: Vec<PendingJoinAttach>,
    /// Per-condition attachment outcomes indexed by original condition ordinal.
    pub(super) outcomes: Vec<JoinAttachOutcome>,
}

/// Reusable iterative traversal stacks for sibling-edge dependency discovery.
pub(super) struct EdgeTopoWalkScratch<'a> {
    /// Reusable shape worklist stack for bound-slot discovery.
    pub(super) shape_stack: Vec<&'a CompiledShape>,
    /// Reusable edge worklist stack for external owner-key discovery.
    pub(super) edge_stack: Vec<&'a CompiledEdge>,
}

/// Typed 64-bit FNV-1a bucket hash key for deduplicating words inside `ReqState::work_buf`.
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct WordHash(pub(super) u64);

/// Next-entry link in the flat collision chain used for alternation union deduplication.
#[derive(Clone, Copy)]
pub(super) enum SeenChainNext {
    /// End of collision chain.
    End,
    /// Index of next entry in `ReqState::seen_entries`.
    Entry(Count),
}

/// One deduplicated word byte range inside `ReqState::work_buf.data`.
#[derive(Clone, Copy)]
pub(super) struct SeenWordEntry {
    /// Inclusive start byte offset in `ReqState::work_buf.data`.
    pub(super) start: Count,
    /// Exclusive end byte offset in `ReqState::work_buf.data`.
    pub(super) end: Count,
    /// Next entry sharing the same hash bucket.
    pub(super) next: SeenChainNext,
}

/// Best candidate literal run accumulated while scanning a `Concat` sequence.
pub(super) enum BestExtract {
    /// No non-empty candidate extracted so far.
    None,
    /// Longest-minimum-length candidate extracted so far.
    Found {
        /// Extracted required word run.
        run: WordRun,
        /// Minimum word byte length in `run.words`.
        min_len: Count,
    },
}

/// Accumulated union state across completed alternation branches.
pub(super) enum AltAcc {
    /// No branch has been merged yet.
    Empty,
    /// Union of completed branches and whether every branch so far was exact.
    Merged {
        /// Unioned required words and fold flags.
        run: WordRun,
        /// Raised only when every merged branch so far was `NodeExtract::Exact`.
        all_exact: Flag,
    },
}

/// Running exactness state across children of a concatenation sequence.
pub(super) struct ConcatProgress<'a> {
    /// Concatenation child nodes.
    pub(super) subs: &'a [Hir],
    /// Index of the current or next child to process.
    pub(super) idx: Count,
    /// Best required literal run observed so far in this concatenation.
    pub(super) best: BestExtract,
    /// Active contiguous exact-atom run.
    pub(super) cur: WordRun,
    /// Raised only while every visited child was exact and no Cartesian overflow occurred.
    pub(super) all_exact: Flag,
}

/// Explicit stack frame for single-pass iterative required-literal extraction over HIR trees.
pub(super) enum ReqFrame<'a> {
    /// Begin extracting required literals from `hir`.
    Enter(&'a Hir),
    /// Downgrade an `Exact` child result into `Required` (used by `Repetition { min >= 1 }`).
    DowngradeExact,
    /// Merge the latest alternation child result and advance to `next_idx`.
    AltMerge {
        /// Alternation branches being unioned.
        subs: &'a [Hir],
        /// Index of the next branch to visit.
        next_idx: Count,
        /// Accumulated union of previous branches.
        acc: AltAcc,
    },
    /// Process element `idx` of a concatenation sequence.
    ConcatStep(ConcatProgress<'a>),
    /// Consume a concatenation child's bottom-up result and resume at `idx`.
    ConcatConsume(ConcatProgress<'a>),
}

/// Single-pass iterative required-literal extraction state with bounded recyclable word buffers.
pub(super) struct ReqState<'a> {
    /// Maximum number of candidate words permitted per node.
    pub(super) limit: Count,
    /// Explicit work stack of pending HIR extraction frames.
    pub(super) stack: Vec<ReqFrame<'a>>,
    /// Value stack holding completed child results.
    pub(super) results: Vec<NodeExtract>,
    /// Bounded LIFO pool of recycled `FusedWordBuf`s avoiding per-node allocations while reclaiming dead spans.
    pub(super) pool: Vec<FusedWordBuf>,
    /// Reusable scratch output buffer swapped with live runs during Cartesian joins and alternation unions.
    pub(super) work_buf: FusedWordBuf,
    /// Raised when an alternation union exceeds `limit`.
    pub(super) merge_overflow: Flag,
    /// Reusable hash-bucket heads for exact byte deduplication during alternation union.
    pub(super) seen_heads: FxHashMap<WordHash, Count>,
    /// Reusable collision-chain entries paired with `seen_heads`.
    pub(super) seen_entries: Vec<SeenWordEntry>,
    /// Peak total byte capacity observed across all live and pooled word buffers (test instrumentation).
    #[cfg(test)]
    pub(super) peak_buf_bytes: Count,
}

/// Stateful helper accumulating literal and regex screen groups for one shape.
pub(super) struct ShapeLiteralScreener<'a, 'b> {
    /// Target needle/regex catalogs and clause literal/regex buffers.
    pub(super) buf: &'a mut ShapeScreenBuf<'b>,
    /// Reusable HIR required-needle buffer for `StringDecoded` regex extraction.
    pub(super) hir_needles: Vec<RequiredNeedle>,
    /// Reusable regex pattern assembly buffer for case-folding `StaticName` screens.
    pub(super) pat_buf: CompilerString,
}

/// Assigns chunk-lane entries for every `ScreenId` owned by compiled `LiteralChunk`s.
pub(super) struct LiteralLaneAssigner {
    /// Dense per-`ScreenId` lane dispatch array.
    pub(super) lanes: Vec<LiteralLane>,
    /// Compiled single-level SIMD Teddy chunks.
    pub(super) chunks: Vec<LiteralChunk>,
}

/// Stateful reverse-incidence builder collecting per-clause anchor kinds.
pub(super) struct IncidenceIndex {
    /// Per-clause anchor kinds.
    pub(super) clause_kinds: Vec<Vec<KindCodeKey>>,
}

/// Stateful reverse-incidence builder collecting trie node ordinals per clause.
pub(super) struct TrieNodeIndex {
    /// Per-clause sorted trie node ordinals.
    pub(super) lists: Vec<Vec<TrieNodeId32>>,
}

/// Flat arena storing borrowed file-guard tags across clauses for O(N) hash deduplication.
pub(super) struct FileGuardArena<'a> {
    /// Contiguous serialized file-guard tag stream.
    pub(super) tags: Vec<FileGuardTag<'a>>,
}

/// Accumulator for flattened screening descriptors and per-clause activation pools.
pub(super) struct AdmitBuffers {
    /// Flat pool of word-packed trie masks referenced by `ClauseActivation`.
    pub(super) delta_trie_words: Vec<TrieWordMask>,
    /// Flat literal screen clause descriptors.
    pub(super) flat_lit_clauses: Vec<FlatLitClause>,
    /// Flat `(start, len)` spans into `flat_lit_ids`.
    pub(super) flat_lit_groups: FlatLitSpans,
    /// Flat literal screen pattern identifiers.
    pub(super) flat_lit_ids: FlatScreenIds,
    /// Flat regex screen clause descriptors.
    pub(super) flat_regex_clauses: Vec<FlatRegexClause>,
    /// Flat regex screen pattern identifiers.
    pub(super) flat_regex_ids: FlatScreenIds,
    /// Pre-merged static base state across always-admitted emit clauses.
    pub(super) always: AlwaysAdmitAcc,
}

/// Reusable byte buffer for directory-prefix extraction without per-clause allocation.
pub(super) struct DirPrefixBuf(pub(super) Vec<u8>);

/// Dual domain-separated SipHash-1-3 hasher producing a non-zero 128-bit `program_id` digest.
pub(super) struct ProgramIdHasher {
    /// Low 64-bit SipHash lane (domain salt 1).
    pub(super) lo: DefaultHasher,
    /// High 64-bit SipHash lane (domain salt 2).
    pub(super) hi: DefaultHasher,
}
