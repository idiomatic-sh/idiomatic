//! Pack-orchestrator work data and stateful builder containers (zero inherent impls).

use crate::direct_match::concepts::binding_root::schema::BindingRootClause;
use crate::direct_match::concepts::compiler_dag_ir::types::OwnerSlotMask;
use crate::direct_match::concepts::compiler_screening::schema::{
    HoistOutcome, NeedleCatalog, ScopedGuardCatalog,
};
use crate::direct_match::concepts::compiler_screening::types::{
    CommentSpec, PruneStats, RegexScreenSpec, ScreenRemap,
};
use crate::direct_match::concepts::compiler_shape::types::{
    ByteBox, KindCodeKey, PrimaryTier, RootFactSpanCmp, SlotBitMask, SlotCapabilityDomain,
};
use crate::direct_match::concepts::compiler_trie::schema::{
    BuiltTries, FieldBindNode, LeafBindingRecord,
};
use crate::direct_match::concepts::program_ir::schema::{
    AncCountQuery, CompiledEdge, CompiledShape, MaxByteOffset, RegexPatternKey,
};
use crate::direct_match::concepts::screen_ir::schema::{RegexScreenEntry, ScreenId};
use crate::direct_match::concepts::vm_fused::schema::{ExcludeGroupSlot, PrefixByte, TrieNodeIdx};
use crate::direct_match::concepts::vm_ir::schema::{
    ClauseFastGate, ClauseId, CompiledNeedle, CompiledRegex, EdgeId, RequiredAdjacentToken, TrieId,
};
use crate::direct_match::concepts::vm_ops::schema::VmTupleCol;
use crate::direct_match::concepts::vm_search::schema::CompiledByteRegex;
use crate::direct_match::concepts::vm_trie::schema::{ClauseSet, TrieNode};
use crate::direct_match::schema::{
    ClauseOwner, CompiledClause, CompiledCondition, CompiledOrGroup, ProgramProfile, RuleOrdinal,
};
use regex_syntax::hir::literal::Seq;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{Count, Flag, KindBits};
use ryo_plan::pattern_plan::types::{MatchValue, Series};
use ryo_relations::description::types::{EscapeIntroducers, ProviderCapabilities};
use std::collections::{BTreeMap, BTreeSet};

/// Pack-local cache deduplicating compiled byte and specialized regexes across clauses.
pub(super) struct PackRegexCache {
    /// Cached lowered `CompiledRegex` keyed by exact pattern source.
    pub(super) compiled: FxHashMap<RegexPatternKey, CompiledRegex>,
    /// Cached raw `CompiledByteRegex` keyed by exact pattern source (`O(1)` `Arc` clone).
    pub(super) raw: FxHashMap<RegexPatternKey, CompiledByteRegex>,
}

/// Cohesive mutable accumulator for compiling whole-file regex screens with pack cache reuse.
pub(super) struct RegexScreenCompileBuf<'a> {
    /// Accumulated case-insensitive ASCII words referenced by `RegexScreenEntry::CiAscii*`.
    pub(super) ci_words: &'a mut Vec<ByteBox>,
    /// Pack-local compiled regex deduplication cache.
    pub(super) cache: &'a mut PackRegexCache,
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

/// Per-rule profile flags tracking which rule ordinals carry unscreened, token-root, unkeyed-sibling, descendant, or CFG clauses.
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

/// Pack-wide CFG and token requirements forced by unscreened clauses.
pub(super) struct UnscreenedPackNeeds {
    /// Raised if any unscreened clause requires control-flow graph construction.
    pub(super) cfg: Flag,
    /// Raised if any unscreened clause requires token stream materialization.
    pub(super) tokens: Flag,
}

/// Stateful pruner dropping redundant pre-parse screens for packs containing unscreened clauses.
pub(super) struct UnscreenedPackPruner<'a> {
    /// Syntax kinds where every clause carries a literal screen.
    pub(super) screened_kinds: FxHashSet<KindBits>,
    /// Pack-wide CFG and token needs forced by unscreened clauses.
    pub(super) pack_needs: UnscreenedPackNeeds,
    /// Raw interned literal needles.
    pub(super) needles: &'a [ByteBox],
    /// Provider escape introducers for unscreened-pack literal selectivity checks.
    pub(super) introducers: EscapeIntroducers,
    /// Whole-file regex screen entries.
    pub(super) regex_entries: &'a [RegexScreenEntry],
    /// Clause indices where lazy literal recovery was applied.
    pub(super) lazy_recovered: FxHashSet<Count>,
    /// Exact pruning counts accumulated across drafts.
    pub(super) stats: PruneStats,
}

/// Stateful compactor remapping live case-insensitive screening word IDs into a dense table.
pub(super) struct CiWordCompactor {
    /// Uncompacted case-insensitive words consumed as live IDs are remapped.
    pub(super) raw_ci_words: Vec<ByteBox>,
    /// Remap table from raw CI word ordinal to compacted ordinal.
    pub(super) ci_remap: Vec<ScreenRemap>,
    /// Compacted live case-insensitive words.
    pub(super) kept_ci_words: Vec<ByteBox>,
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

/// Mutable builder node used only during `build_exclude_prefix_index`.
pub(super) struct PrefixBuildNode {
    /// Outgoing byte transitions in sorted key order.
    pub(super) edges: BTreeMap<PrefixByte, TrieNodeIdx>,
    /// Terminal excluded group slot.
    pub(super) group: ExcludeGroupSlot,
}

/// Mutable prefix-trie arena builder used only during `build_exclude_prefix_index`.
pub(super) struct PrefixTrieBuilder {
    /// Builder nodes allocated sequentially starting from root `0`.
    pub(super) nodes: Vec<PrefixBuildNode>,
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
