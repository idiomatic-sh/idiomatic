//! Pure data shapes for `DispatchTrie` building, leaf field bindings, and iterative split planning.

use super::types::{
    AsciiByteIdx, ChildScanKey, EntrySpan, FieldBindIdx, FieldScore, FirstByteLut, KeyByteSlice,
    KindGroupSpan, KindLutOp, NotInSplitKind, OwnedBuildCtx, PendingKindSlot, RegexKey, ResultSlot,
    SplitKind, TrailSlot, TrieArenaIdx, TrieDepth, UsedFieldNode,
};
use crate::direct_match::concepts::compiler_dag_ir::schema::{
    ClauseIr, DagAtom, DagFieldEdge, ShapeIr,
};
use crate::direct_match::concepts::compiler_dag_ir::types::{
    AtomBitMask, AtomSlotIdx, FieldNodeMask, IrNodeIdx,
};
use crate::direct_match::concepts::compiler_shape::types::{
    ByteBox, ClauseU16, CompilerByte, CompilerBytes, FactSpanCmpKey, FirstByteInfo, KindCodeKey,
    RootFactSpanCmp, ThroughFieldKinds, WordSlice,
};
use crate::direct_match::concepts::program_ir::schema::{
    ClauseScopedGuards, CompiledEdge, CompiledShape,
};
use crate::direct_match::concepts::vm_ir::schema::{ClauseId, CompiledRegex, KindFilter, TrieId};
use crate::direct_match::concepts::vm_trie::schema::{
    ChildScanFact, ClauseSet, TextTrie, TrieNode,
};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, SemanticEdge};
use ryo_language::{Count, FieldCode, Flag, KindBits, SyntaxProperty};
use ryo_relations::description::types::{BindingTargetSource, MultiValuedFields};

/// One entered `DagFieldEdge` trail binding along a `DecisionDag` path.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FieldBindNode {
    /// Parent link in `field_bindings`, or `NO_FIELD_BIND` at root.
    pub(crate) parent: FieldBindIdx,
    /// Lowered node index (`1..64`) inside `NodeClauseIr::nodes`.
    pub(crate) field_node_idx: IrNodeIdx,
    /// Runtime `DagTrail` slot index holding the bound child node.
    pub(crate) trail_idx: TrailSlot,
    /// Arena index of the `TrieNode::Field` node that bound this child.
    pub(crate) trie_node_idx: TrieArenaIdx,
}

/// One clause entry reaching a finalized trie leaf with its exact consumed `DagFieldEdge` bindings.
#[derive(Clone, Copy, Debug)]
pub(crate) struct LeafEntryBinding {
    /// Compact 16-bit clause ordinal.
    pub(crate) cid: ClauseU16,
    /// Bitmask of `NodeClauseIr::nodes` indices (`1..64`) descended along this leaf's path.
    pub(crate) consumed_fields: FieldNodeMask,
    /// Head index in `BuiltTries::field_bindings` (`NO_FIELD_BIND` if none).
    pub(crate) field_bind_head: FieldBindIdx,
}

/// Compile-time field-binding records for every clause entry reaching one allocated trie leaf.
pub(crate) struct LeafBindingRecord {
    /// Arena index of the allocated `SingleLeaf` or `Leaf` node.
    pub(crate) leaf_id: TrieId,
    /// Deduplicated per-clause field bindings reaching `leaf_id`.
    pub(crate) entries: Box<[LeafEntryBinding]>,
}

/// Completed per-kind dispatch tries and exact leaf field-binding tables.
pub(crate) struct BuiltTries {
    /// Flat arena of dispatch-trie nodes.
    pub(crate) arena: Vec<TrieNode>,
    /// Live clause bitset at each trie node.
    pub(crate) node_live: Vec<ClauseSet>,
    /// Root trie node per syntax kind.
    pub(crate) kind_tries: Box<[TrieId]>,
    /// Root trie node per excluded syntax kind.
    pub(crate) exclude_kind_tries: Box<[TrieId]>,
    /// Per-clause flag indicating text/op was fully indexed in the trie.
    pub(crate) fully_text_indexed: Box<[Flag]>,
    /// Parent-linked pool of entered `DagFieldEdge` trail bindings.
    pub(crate) field_bindings: Vec<FieldBindNode>,
    /// Per-leaf exact `(cid, consumed_fields, field_bind_head)` records for direct `DirectLeaf`/`ResumeLeaf` emission.
    pub(crate) leaf_bindings: Vec<LeafBindingRecord>,
}

/// Pack-level kind buckets and provider contracts passed to `trie::build_all_tries`.
#[derive(Clone, Copy)]
pub(crate) struct TriePackInputs<'a> {
    /// Emit node/element clauses indexed by root syntax kind.
    pub(crate) emit_by_kind: &'a [Vec<ClauseId>],
    /// Exclude node/element clauses indexed by root syntax kind.
    pub(crate) exclude_by_kind: &'a [Vec<ClauseId>],
    /// Exclusive upper bound on grammar kind codes.
    pub(crate) max_kind: Count,
    /// Mask of AST node-only kinds.
    pub(crate) node_kinds: KindMask,
    /// Provider multi-valued field capability contract.
    pub(crate) multi_valued_fields: MultiValuedFields,
    /// Provider binding-target representation capability.
    pub(crate) binding_target_source: BindingTargetSource,
}

/// Active clause entry threaded through single-IR dispatch-trie construction.
#[derive(Clone, Copy)]
pub(crate) struct Entry<'a> {
    /// Compact 16-bit clause identifier.
    pub(crate) cid: ClauseU16,
    /// Lowered single-IR clause (`Node` vs `Passthrough`).
    pub(crate) ir: &'a ClauseIr,
    /// Original or ascended `CompiledShape` used ONLY for `Passthrough` and `AscendedParent` filter views.
    pub(crate) raw_shape: &'a CompiledShape,
    /// Active node index inside `NodeClauseIr::nodes` (`0` = root, `NO_IR_NODE` when `Passthrough`/`AscendedParent`).
    pub(crate) node_idx: IrNodeIdx,
    /// Bitmask of unconsumed `DagAtom`s on `node_idx` (`0` when `Passthrough`/`AscendedParent`).
    pub(crate) atoms_rem: AtomBitMask,
    /// Saved root unconsumed `DagAtom` bitmask restored on `ResetToRoot`.
    pub(crate) root_atoms_rem: AtomBitMask,
    /// Bitmask of `NodeClauseIr::nodes` indices (`1..64`) descended along this path.
    pub(crate) consumed_fields: FieldNodeMask,
    /// Head index in `TrieBuildState::field_bindings` (`NO_FIELD_BIND` at root).
    pub(crate) field_bind_head: FieldBindIdx,
    /// Whether text or operator spelling has been checked along this path.
    pub(crate) text_or_op: Flag,
    /// Root fact-vs-span comparison key, if any.
    pub(crate) root_fact_cmp_span: RootFactSpanCmp,
}

/// Immutable split-history context passed down during trie construction.
#[derive(Clone, Copy)]
pub(crate) struct BuildCtx<'a> {
    /// Current trie depth.
    pub(crate) depth: TrieDepth,
    /// Current runtime `DagTrail` length (`1` at root, incremented on `Field`/`Parent`).
    pub(crate) trail_len: TrailSlot,
    /// Exclusive upper bound on grammar kind codes.
    pub(crate) max_kind: Count,
    /// Mask of node-only grammar kinds.
    pub(crate) node_kinds: KindMask,
    /// Multi-valued field contract for forbidding `ResetToRoot` inside repeated field traversals.
    pub(crate) multi_valued_fields: &'a MultiValuedFields,
    /// Raised while inside any repeated/multi-valued field descent path from root.
    pub(crate) in_multi_field: Flag,
    /// Raised once traversal passed a multi-branch `ChildKind` split (forbids downstream `StreamExists` fields).
    pub(crate) after_child_kind: Flag,
}

/// Active view of an `Entry`'s current shape during `DecisionDag` compilation.
pub(crate) enum ActiveShapeIr<'a> {
    /// Lowered single-IR AST node (`ClauseIr::Node` at `AtOrBelowRoot`).
    Ir(&'a ShapeIr),
    /// Unlowered `CompiledShape` (`ClauseIr::Passthrough` or `TrieAscent::AscendedParent` filter view).
    Raw(&'a CompiledShape),
}

/// Reusable collector gathering distinct allowed child kinds for a through-wrapped field edge.
pub(crate) struct ThroughKindCollector {
    /// Distinct allowed immediate child kinds for the current edge.
    pub(crate) allowed: Vec<KindBits>,
    /// Deduplication set for `allowed`.
    pub(crate) seen_set: FxHashSet<KindBits>,
}

/// Co-mutated state for scoring candidate field splits across active entries.
pub(crate) struct FieldScoreState {
    /// O(1) lookup set of field codes already split at the current level.
    pub(crate) used_set: FxHashSet<FieldCode>,
    /// Per-entry deduplication set of candidate field codes.
    pub(crate) seen_for_entry: FxHashSet<FieldCode>,
    /// Accumulated heuristic scores by candidate field code.
    pub(crate) scores: FxHashMap<FieldCode, FieldScore>,
}

/// Outcome of locating an eligible unconsumed `DagFieldEdge` for a field.
pub(crate) enum DagFieldPick<'a> {
    /// No eligible unconsumed field edge for this field.
    Absent,
    /// Eligible `DagFieldEdge`.
    Found(&'a DagFieldEdge),
}

/// Outcome of locating a `ThroughFieldEntry` for a field.
pub(crate) enum ThroughFieldLookup<'a> {
    /// No through-field entry matches the field.
    Absent,
    /// Matching through-field kinds classification.
    Found(&'a ThroughFieldKinds),
}

/// Outcome of locating a direct positive node-only raw field edge.
pub(crate) enum RawFieldEdgeLookup<'a> {
    /// No matching direct raw field edge exists.
    Absent,
    /// Matching raw `CompiledEdge`.
    Found(&'a CompiledEdge),
}

/// Extracted exact word slice paired with an optional `DagAtom` bit to consume.
pub(crate) enum ExactTextPick<'a> {
    /// Entry has no exact constraint for this split dimension.
    Absent,
    /// Entry matched a `DagAtom` at `bit`.
    Atom {
        /// Atom bit ordinal inside `ShapeIr::atoms`.
        bit: AtomSlotIdx,
        /// Accepted exact byte words.
        words: WordSlice<'a>,
    },
    /// Passthrough / ascended-parent filter match.
    Raw(WordSlice<'a>),
}

/// First unconsumed `DagAtom` selected for exhaustive draining.
pub(crate) enum PickedAtom<'a> {
    /// Every entry at this trie node has zero remaining `DagAtom`s.
    Absent,
    /// First unconsumed `DagAtom` to drain.
    Atom(&'a DagAtom),
}

/// Frequency counter paired with a representative `&CompiledRegex` for `FactRegex` splitting.
#[derive(Clone, Copy)]
pub(crate) struct FactRegexCount<'a> {
    /// Number of matching entries.
    pub(crate) count: Count,
    /// Representative compiled regex.
    pub(crate) regex: &'a CompiledRegex,
}

/// Zero-copy source for a `TextRegex` split candidate.
#[derive(Clone, Copy)]
pub(crate) enum TextRegexSource<'a> {
    /// Borrowed literal byte prefix (`DagAtom::SourcePrefix`).
    Prefix(CompilerBytes<'a>),
    /// Borrowed compiled regex (`DagAtom::SourceRegex`).
    Regex(&'a CompiledRegex),
}

/// Extracted source-text regex/prefix atom candidate.
#[derive(Clone, Copy)]
pub(crate) enum TextRegexAtom<'a> {
    /// No matching source-text regex/prefix atom.
    Absent,
    /// Matched `SourcePrefix` or `SourceRegex`.
    Found {
        /// Canonical zero-copy key.
        key: RegexKey<'a>,
        /// Borrowed regex source.
        source: TextRegexSource<'a>,
    },
}

/// Frequency counter paired with a representative `TextRegexSource`.
#[derive(Clone, Copy)]
pub(crate) struct TextRegexCount<'a> {
    /// Number of matching entries.
    pub(crate) count: Count,
    /// Representative regex/prefix source.
    pub(crate) source: TextRegexSource<'a>,
}

/// Frequency counter paired with representative `ChildFactScan` payloads.
#[derive(Clone, Copy)]
pub(crate) struct ChildScanCount<'a> {
    /// Number of matching entries.
    pub(crate) count: Count,
    /// Representative child kind filter.
    pub(crate) kinds: &'a KindFilter,
    /// Representative optional borrowed-text fact test.
    pub(crate) fact: &'a ChildScanFact,
}

/// Co-mutated frequency counter and per-entry deduplication set for `ChildFactScan` splits.
pub(crate) struct ChildScanCounter<'a> {
    /// Accumulated counts per canonical child-scan key.
    pub(crate) counts: FxHashMap<ChildScanKey<'a>, ChildScanCount<'a>>,
    /// Per-entry deduplication set preventing double-counting duplicate atoms on one entry.
    pub(crate) seen: FxHashSet<ChildScanKey<'a>>,
}

/// Flat key-entry pair sorted before grouping into a `KindBucketsPlan`.
#[derive(Clone, Copy)]
pub(crate) struct KindEntry<'a> {
    /// Syntax kind or tag key.
    pub(crate) key: KindCodeKey,
    /// Active trie entry routed to `key`.
    pub(crate) entry: Entry<'a>,
}

/// Flat CSR representation of sorted kind buckets plus overflow entries beyond `u16::MAX` keys.
pub(crate) struct KindBucketsPlan<'a> {
    /// Contiguous entries grouped by `groups`.
    pub(crate) entries_flat: Vec<Entry<'a>>,
    /// Sorted unique kind bucket spans (`len <= u16::MAX`).
    pub(crate) groups: Vec<KindGroupSpan>,
    /// Overflow entries that exceeded the `u16::MAX` distinct-key limit.
    pub(crate) overflow: Vec<Entry<'a>>,
}

/// Grouped kind bucket spans paired with the count of entries retained before overflow.
pub(crate) struct GroupedKindSpans {
    /// Sorted unique kind bucket spans (`len <= max_groups`).
    pub(crate) groups: Vec<KindGroupSpan>,
    /// Count of leading entries in the sorted buffer covered by `groups`.
    pub(crate) kept_entries: Count,
}

/// Flat word-entry pair sorted before grouping into a `TextSplitPlan`.
#[derive(Clone, Copy)]
pub(crate) struct TextKeyEntry<'a> {
    /// Borrowed exact word key.
    pub(crate) word: KeyByteSlice<'a>,
    /// Active trie entry routed to `word`.
    pub(crate) entry: Entry<'a>,
}

/// Contiguous word bucket span inside a flat `TextSplitPlan`.
#[derive(Clone, Copy)]
pub(crate) struct TextGroupSpan<'a> {
    /// Borrowed exact word key.
    pub(crate) word: KeyByteSlice<'a>,
    /// Slice span inside `TextSplitPlan::entries_flat`.
    pub(crate) span: EntrySpan,
}

/// Owned word paired with its resolved child `TrieId` for `TextTrie` / dense table assembly.
pub(crate) struct TextBranchTarget {
    /// Owned byte word.
    pub(crate) word: ByteBox,
    /// Resolved child trie node ID.
    pub(crate) target: TrieId,
}

/// Flat `(ASCII byte, entry)` pair sorted before deduplicating `FirstByte` buckets.
#[derive(Clone, Copy)]
pub(crate) struct FirstByteEntry<'a> {
    /// ASCII byte index (`0..128`).
    pub(crate) byte: AsciiByteIdx,
    /// Active trie entry accepted on `byte`.
    pub(crate) entry: Entry<'a>,
}

/// Restricted entry paired with its original input ordinal and first-byte info.
#[derive(Clone, Copy)]
pub(crate) struct RestrictedFirstByte<'a> {
    /// Original slice ordinal preserving deterministic tie order.
    pub(crate) ordinal: Count,
    /// Active trie entry.
    pub(crate) entry: Entry<'a>,
    /// Precomputed ASCII first-byte acceptance mask.
    pub(crate) info: FirstByteInfo,
}

/// Borrowed through-wrapped narrow field entry awaiting disjointness check against direct kinds.
#[derive(Clone, Copy)]
pub(crate) struct ThroughNarrowItem<'a> {
    /// Active root entry.
    pub(crate) entry: Entry<'a>,
    /// Borrowed narrow allowed child kinds.
    pub(crate) kinds: &'a [KindBits],
    /// Precomputed `KindMask` of `kinds`.
    pub(crate) kind_mask: KindMask,
}

/// Co-mutated partition accumulator used while partitioning entries for a `Field` split.
pub(crate) struct FieldPartitionWork<'a> {
    /// Direct narrow-kind field entries awaiting grouping.
    pub(crate) direct_raw: Vec<KindEntry<'a>>,
    /// Bitset of kind codes present in `direct_raw`.
    pub(crate) occupied_kinds: KindMask,
    /// Through-wrapped narrow entries awaiting disjointness check.
    pub(crate) through_narrow: Vec<ThroughNarrowItem<'a>>,
    /// Direct wide-kind field entries.
    pub(crate) any_kind_entries: Vec<Entry<'a>>,
    /// Through-wrapped entries routed to wide/present fallback.
    pub(crate) through_present: Vec<Entry<'a>>,
    /// Entries guarded by `not field(...)`.
    pub(crate) absent_entries: Vec<Entry<'a>>,
    /// Entries requiring multiple distinct children on this field.
    pub(crate) multi_entries: Vec<Entry<'a>>,
    /// Entries unconstrained on this field.
    pub(crate) wildcard: Vec<Entry<'a>>,
    /// Newly created `FieldBindNode` records to append into `TrieBuildState::field_bindings`.
    pub(crate) new_binds: Vec<FieldBindNode>,
    /// Base arena index in `TrieBuildState::field_bindings` for `new_binds`.
    pub(crate) base_bind: FieldBindIdx,
}

/// Planned `KindLut`-backed split ready for iterative scheduling.
pub(crate) struct KindLutSplitPlan<'a> {
    /// Split node variant.
    pub(crate) op: KindLutOp,
    /// Live clause set at this trie node.
    pub(crate) live: ClauseSet,
    /// Grouped kind buckets.
    pub(crate) buckets: KindBucketsPlan<'a>,
    /// Context for kind bucket children.
    pub(crate) branch_ctx: OwnedBuildCtx,
    /// Wildcard entries.
    pub(crate) wildcard: Vec<Entry<'a>>,
    /// Context for wildcard child.
    pub(crate) wild_ctx: OwnedBuildCtx,
}

/// Planned `TextTrie` or dense enum table split ready for iterative scheduling.
pub(crate) struct TextSplitPlan<'a> {
    /// Text/op/fact dimension.
    pub(crate) kind: SplitKind,
    /// Live clause set at this trie node.
    pub(crate) live: ClauseSet,
    /// Contiguous branch entries grouped by `groups`.
    pub(crate) entries_flat: Vec<Entry<'a>>,
    /// Sorted unique word groups.
    pub(crate) groups: Vec<TextGroupSpan<'a>>,
    /// Matched clause IDs across all non-wildcard branches.
    pub(crate) branch_cids: Vec<ClauseU16>,
    /// Wildcard entries.
    pub(crate) wildcard: Vec<Entry<'a>>,
    /// Context for all child branches.
    pub(crate) next_ctx: OwnedBuildCtx,
}

/// Planned 128-entry ASCII `FirstByte` split ready for iterative scheduling.
pub(crate) struct FirstByteSplitPlan<'a> {
    /// Live clause set at this trie node.
    pub(crate) live: ClauseSet,
    /// 128-entry ASCII slot table.
    pub(crate) lut: FirstByteLut,
    /// Contiguous entries for deduplicated ASCII buckets.
    pub(crate) entries_flat: Vec<Entry<'a>>,
    /// Deduplicated bucket spans (`len <= 255`).
    pub(crate) bucket_spans: Vec<EntrySpan>,
    /// Non-ASCII / empty fallback entries.
    pub(crate) non_ascii: Vec<Entry<'a>>,
    /// Wildcard entries.
    pub(crate) wildcard: Vec<Entry<'a>>,
    /// Branch clause set covering all restricted entries.
    pub(crate) branch_clauses: ClauseSet,
    /// Context for all child branches.
    pub(crate) next_ctx: OwnedBuildCtx,
}

/// Planned `TrieNode::Field` split ready for iterative scheduling.
pub(crate) struct FieldSplitPlan<'a> {
    /// Split field code.
    pub(crate) field: FieldCode,
    /// Pre-reserved arena placeholder node ID.
    pub(crate) field_node_id: TrieId,
    /// Newly allocated `FieldBindNode` records to append to `TrieBuildState`.
    pub(crate) new_binds: Vec<FieldBindNode>,
    /// Direct narrow-kind child buckets.
    pub(crate) by_kind: KindBucketsPlan<'a>,
    /// Through-wrapped narrow-kind buckets (wrapped in `ResetToRoot`).
    pub(crate) through_by_kind: KindBucketsPlan<'a>,
    /// Direct wide-kind child entries.
    pub(crate) any_kind_entries: Vec<Entry<'a>>,
    /// Through-wrapped present entries.
    pub(crate) through_present: Vec<Entry<'a>>,
    /// Absent-field branch entries.
    pub(crate) absent_entries: Vec<Entry<'a>>,
    /// Multi-child branch entries.
    pub(crate) multi_entries: Vec<Entry<'a>>,
    /// Wildcard branch entries.
    pub(crate) wildcard: Vec<Entry<'a>>,
    /// Whether the child traversal enters or remains in a multi-valued field.
    pub(crate) child_in_multi: Flag,
}

/// Planned binary split kind (one `matched` branch + one `wildcard` branch).
pub(crate) enum BinarySplitOp<'a> {
    /// `SplitKey::NotInText` / `NotInStaticName` / `NotInStringDecoded`.
    NotIn {
        /// Negated-set dimension.
        kind: NotInSplitKind,
        /// Prebuilt exclusion `TextTrie`.
        excluded: TextTrie,
    },
    /// `SplitKey::ScopedGuards`.
    ScopedGuards(ClauseScopedGuards),
    /// `SplitKey::FactZero`.
    FactZero(SyntaxProperty),
    /// `SplitKey::HasSemanticEdge`.
    HasSemanticEdge(SemanticEdge),
    /// `SplitKey::FactCmpSpan`.
    FactCmpSpan(FactSpanCmpKey),
    /// `SplitKey::HasByte`.
    HasByte(CompilerByte),
    /// `SplitKey::FactRegex`.
    FactRegex {
        /// Syntax property tested.
        property: SyntaxProperty,
        /// Compiled regex matcher.
        regex: CompiledRegex,
        /// Required polarity.
        expect_match: Flag,
    },
    /// `SplitKey::TextRegex`.
    TextRegex {
        /// Compiled regex matcher.
        regex: CompiledRegex,
        /// Required polarity.
        expect_match: Flag,
    },
    /// `TrieNode::ChildFactScan`.
    ChildFactScan {
        /// Child syntax kind filter.
        kinds: KindFilter,
        /// Optional borrowed-text fact predicate.
        fact: ChildScanFact,
        /// Required polarity.
        expect_exists: Flag,
    },
    /// Exhaustive drained single `DagAtom`.
    DrainAtom {
        /// Borrowed drained `DagAtom`.
        atom: &'a DagAtom,
        /// Matched clause IDs for branch `ClauseSet` construction.
        matched_cids: Vec<ClauseU16>,
    },
}

/// Concrete branch split plan emitted by split planners and scheduled iteratively.
pub(crate) enum SplitBranch<'a> {
    /// Multi-branch `KindLut` split (`Tag`, `ParentKind`, `ParentAscend`, `ChildKind`).
    KindLut(Box<KindLutSplitPlan<'a>>),
    /// Multi-branch exact text/op/fact `TextTrie` or dense enum table split.
    Text(Box<TextSplitPlan<'a>>),
    /// 128-entry ASCII `FirstByte` split.
    FirstByte(Box<FirstByteSplitPlan<'a>>),
    /// Binary split (`matched` + `wildcard`).
    Binary {
        /// Specific binary split operator.
        op: BinarySplitOp<'a>,
        /// Live clause set at this trie node.
        live: ClauseSet,
        /// Matched branch entries.
        matched: Vec<Entry<'a>>,
        /// Wildcard branch entries.
        wildcard: Vec<Entry<'a>>,
        /// Context for both child branches.
        next_ctx: OwnedBuildCtx,
    },
    /// `TrieNode::Field` split.
    Field {
        /// Partitioned field split plan.
        plan: Box<FieldSplitPlan<'a>>,
        /// Base context at the current node.
        ctx: OwnedBuildCtx,
    },
    /// `TrieNode::ResetToRoot` wrapper.
    ResetToRoot {
        /// Live clause set at this trie node.
        live: ClauseSet,
        /// Entries restored to root shape view.
        reset_entries: Vec<Entry<'a>>,
        /// Restored root context.
        next_ctx: OwnedBuildCtx,
    },
}

/// Outcome of `choose_split_plan`: either a planned branch split or leaf finalization.
pub(crate) enum SplitPlan<'a> {
    /// No further splits apply; finalize a leaf node.
    Leaf,
    /// Schedule and assemble a planned branch split.
    Branch(Box<SplitBranch<'a>>),
}

/// Scheduled through-wrapped kind bucket slot awaiting `ResetToRoot` wrapping and `KindLut` assembly.
pub(crate) struct PendingThroughSlot {
    /// Syntax kind key.
    pub(crate) key: KindCodeKey,
    /// Result slot holding the compiled child `TrieId`.
    pub(crate) slot: ResultSlot,
    /// Live clause set for the `ResetToRoot` wrapper node.
    pub(crate) live: ClauseSet,
}

/// Scheduled exact-word branch slot awaiting `TextTrie` or dense-table assembly.
pub(crate) struct PendingTextSlot {
    /// Owned exact byte word.
    pub(crate) word: ByteBox,
    /// Result slot holding the compiled child `TrieId`.
    pub(crate) slot: ResultSlot,
}

/// Pending `any_kind` child slot of a `TrieNode::Field`.
pub(crate) enum PendingAnyKind {
    /// Direct child branch (`TrieId` used directly).
    Direct(ResultSlot),
    /// Through-present branch wrapped in `TrieNode::ResetToRoot` when non-empty.
    ThroughReset {
        /// Result slot holding the compiled child `TrieId`.
        slot: ResultSlot,
        /// Live clause set for the `ResetToRoot` wrapper node.
        live: ClauseSet,
    },
}

/// Pending assembly descriptor for finalizing a pre-reserved `TrieNode::Field` placeholder.
pub(crate) struct PendingFieldSplit {
    /// Split field code.
    pub(crate) field: FieldCode,
    /// Reserved arena placeholder ID.
    pub(crate) field_node_id: TrieId,
    /// Scheduled direct kind bucket slots.
    pub(crate) direct_slots: Vec<PendingKindSlot>,
    /// Scheduled through-wrapped kind bucket slots.
    pub(crate) through_slots: Vec<PendingThroughSlot>,
    /// Branch clause set covering all direct and through kind buckets.
    pub(crate) branch_clauses: ClauseSet,
    /// Pending `any_kind` branch.
    pub(crate) any_kind: PendingAnyKind,
    /// Absent branch result slot.
    pub(crate) absent_slot: ResultSlot,
    /// Multi-child branch result slot.
    pub(crate) multi_slot: ResultSlot,
    /// Wildcard branch result slot.
    pub(crate) wild_slot: ResultSlot,
}

/// Pending assembly descriptor popped after all child `Expand` steps finish.
pub(crate) enum PendingSplit<'a> {
    /// Assemble a `KindLut`-backed node (`Tag`, `ParentKind`, `Parent`, `ChildKind`).
    KindLut {
        /// Split node variant.
        op: KindLutOp,
        /// Live clause set.
        live: ClauseSet,
        /// Scheduled kind bucket result slots.
        slots: Vec<PendingKindSlot>,
        /// Branch clause set covering all kind buckets.
        branch_clauses: ClauseSet,
        /// Wildcard child result slot.
        wild_slot: ResultSlot,
    },
    /// Assemble a `TextTrie` or dense enum table split node.
    Text {
        /// Text/op/fact split dimension.
        kind: SplitKind,
        /// Provider binding-target representation.
        binding_target_source: BindingTargetSource,
        /// Live clause set.
        live: ClauseSet,
        /// Scheduled word branch result slots.
        slots: Vec<PendingTextSlot>,
        /// Branch clause set covering all matched words.
        branch_clauses: ClauseSet,
        /// Wildcard child result slot.
        wild_slot: ResultSlot,
    },
    /// Assemble a `FirstByteSplit` node.
    FirstByte {
        /// Live clause set.
        live: ClauseSet,
        /// 128-entry ASCII slot table.
        lut: FirstByteLut,
        /// Scheduled bucket result slots.
        bucket_slots: Vec<ResultSlot>,
        /// Non-ASCII child result slot.
        non_ascii_slot: ResultSlot,
        /// Wildcard child result slot.
        wild_slot: ResultSlot,
        /// Branch clause set covering restricted entries.
        branch_clauses: ClauseSet,
    },
    /// Assemble a binary split node (`matched` + `wildcard`).
    Binary {
        /// Specific binary split operator.
        op: BinarySplitOp<'a>,
        /// Provider binding-target representation (used by `DrainAtom`).
        binding_target_source: BindingTargetSource,
        /// Live clause set.
        live: ClauseSet,
        /// Matched branch result slot.
        next_slot: ResultSlot,
        /// Wildcard branch result slot.
        wild_slot: ResultSlot,
    },
    /// Finalize a pre-reserved `TrieNode::Field` placeholder node.
    Field(Box<PendingFieldSplit>),
    /// Assemble a `TrieNode::ResetToRoot` wrapper node.
    ResetToRoot {
        /// Live clause set.
        live: ClauseSet,
        /// Inner reset root child result slot.
        next_slot: ResultSlot,
    },
}

/// One frame on the explicit iterative dispatch-trie construction worklist stack.
pub(crate) enum BuildStep<'a> {
    /// Expand a slice of active entries under `ctx` and write the resulting `TrieId` to `dest`.
    Expand {
        /// Contiguous entry slice inside `TrieWorklist::entry_buf`.
        entries: EntrySpan,
        /// `Copy` split-history context.
        ctx: OwnedBuildCtx,
        /// Destination slot in `TrieWorklist::results`.
        dest: ResultSlot,
    },
    /// Assemble a split node once all of its child result slots have been populated.
    Assemble {
        /// Pending node assembly metadata.
        pending: PendingSplit<'a>,
        /// Destination slot in `TrieWorklist::results`.
        dest: ResultSlot,
    },
    /// Reclaim temporary entry slices appended above `mark` after a subtree finishes.
    TruncateEntries {
        /// Saved `TrieWorklist::entry_buf` length to restore.
        mark: Count,
    },
}

/// Explicit heap-allocated worklist driving stack-safe iterative `DispatchTrie` construction.
pub(crate) struct TrieWorklist<'a> {
    /// LIFO stack of pending expansion, assembly, and reclamation steps.
    pub(crate) steps: Vec<BuildStep<'a>>,
    /// Resolved `TrieId`s indexed by `ResultSlot`.
    pub(crate) results: Vec<TrieId>,
    /// Contiguous stack-disciplined buffer of active `Entry` slices.
    pub(crate) entry_buf: Vec<Entry<'a>>,
    /// Parent-linked nodes storing split `FieldCode` histories.
    pub(crate) used_field_nodes: Vec<UsedFieldNode>,
    /// Reusable scratch slice populated from `used_fields_head` before each split choice.
    pub(crate) used_fields_scratch: Vec<FieldCode>,
    /// Reusable scratch slice populated from `root_used_fields_head` before each split choice.
    pub(crate) root_used_fields_scratch: Vec<FieldCode>,
}
