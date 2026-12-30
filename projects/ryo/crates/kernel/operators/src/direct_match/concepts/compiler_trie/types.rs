//! Typed indices, split enums, and builder work types for `DispatchTrie` compilation.

use crate::direct_match::concepts::compiler_dag_ir::types::AtomSlotIdx;
use crate::direct_match::concepts::compiler_shape::types::{
    ClauseU16, CompilerByte, CostBucket, KindCodeKey, RarityScore, WordSlice,
};
use crate::direct_match::concepts::program_ir::schema::{ClauseScopedGuards, CompiledShape};
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{Count, FieldCode, Flag, KindBits, SyntaxProperty};
use ryo_relations::description::types::{BindingTargetSource, MultiValuedFields};

/// Bitmask tracking which dispatch-trie split dimensions have been used.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TrieMask(
    /// Bitset of `USED_*` constants.
    pub(crate) u32,
);

/// Current nesting depth during dispatch-trie construction.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct TrieDepth(
    /// Depth counter.
    pub(crate) u8,
);

/// Runtime `DagTrail` slot index (`0` = root, incremented on `Field`/`Parent`).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct TrailSlot(
    /// Underlying 8-bit trail slot index.
    pub(crate) u8,
);

/// Index into the parent-linked `field_bindings` arena (`NO_FIELD_BIND` when empty).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct FieldBindIdx(
    /// Underlying 32-bit field-binding arena index.
    pub(crate) u32,
);

/// Arena index of a `TrieNode` stored as a raw 32-bit ordinal.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct TrieArenaIdx(
    /// Underlying 32-bit trie node arena index.
    pub(crate) u32,
);

/// Parent-linked index into the iterative builder's `used_fields` arena (`NO_USED_FIELD` when empty).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct UsedFieldIdx(
    /// Underlying 32-bit used-field node index.
    pub(crate) u32,
);

/// Index into the iterative builder's resolved child `TrieId` result table.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ResultSlot(
    /// Underlying slot ordinal.
    pub(crate) usize,
);

/// Number of direct parent ascent hops (`0` = none, `1..=4` = valid hop count).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ParentSteps(
    /// Hop count.
    pub(crate) u8,
);

/// Dense deterministic ordinal for a `Comparison` operator.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ComparisonCode(
    /// Operator ordinal.
    pub(crate) u8,
);

/// Bucket slot index inside a `FirstByteSplit` lookup table (`0..=254`).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct FirstByteSlot(
    /// Bucket ordinal.
    pub(crate) u8,
);

/// 7-bit ASCII byte ordinal (`0..128`).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct AsciiByteIdx(
    /// ASCII byte value.
    pub(crate) u8,
);

/// Compact 16-bit frequency counter used when scoring candidate split bytes.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct TrieByteFreq(
    /// Entry frequency count.
    pub(crate) u16,
);

/// 256-entry frequency table tracking how many clauses require each byte value.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ByteCountTable(
    /// Per-byte frequency counts.
    pub(crate) [u16; 256],
);

/// Single 64-bit word from a 256-bit byte presence mask.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ByteMaskWord(
    /// Raw 64-bit mask word.
    pub(crate) u64,
);

/// Small bounded inline list length (`0..=3`).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct SmallListLen(
    /// Active element count.
    pub(crate) u8,
);

/// Minimum repetition count key component for `CompiledRegex::PrefixAsciiClass`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct KeyMinRep(
    /// Minimum repetition count.
    pub(crate) u8,
);

/// Hashable/orderable 128-bit ASCII bitmask key component.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct KeyAsciiMask(
    /// Low and high 64-bit ASCII bitmask words.
    pub(crate) [u64; 2],
);

/// Hashable/orderable borrowed byte slice key.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct KeyByteSlice<'a>(
    /// Borrowed byte slice.
    pub(crate) &'a [u8],
);

/// Hashable/orderable borrowed slice of boxed byte words.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct KeyWordSlice<'a>(
    /// Borrowed word slice.
    pub(crate) &'a [Box<[u8]>],
);

/// Hashable/orderable borrowed slice of syntax kind bits.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct KeyKindSlice<'a>(
    /// Borrowed kind-bit slice.
    pub(crate) &'a [KindBits],
);

/// Hashable/orderable owned sorted unique clause-ID list used to deduplicate `FirstByte` buckets.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct KeyClauseList(
    /// Deduplicated sorted 16-bit clause IDs.
    pub(crate) Box<[ClauseU16]>,
);

/// 128-entry ASCII lookup table mapping first bytes to deduplicated bucket slots.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FirstByteLut(
    /// Raw 128-byte slot lookup table.
    pub(crate) [u8; 128],
);

/// Fixed-capacity inline list of up to 3 used `HasByte` values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct UsedByteList {
    /// Stored bytes in insertion order.
    pub(crate) items: [CompilerByte; 3],
    /// Number of valid bytes in `items` (`0..=3`).
    pub(crate) len: SmallListLen,
}

/// Contiguous slice range `(start, len)` into the iterative worklist's flat entry buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct EntrySpan {
    /// Inclusive starting index in the entry buffer.
    pub(crate) start: Count,
    /// Number of entries in this slice.
    pub(crate) len: Count,
}

/// Parent-linked node storing one already-split field code in the iterative worklist.
#[derive(Clone, Copy, Debug)]
pub(crate) struct UsedFieldNode {
    /// Parent link, or `NO_USED_FIELD` at the head of an empty list.
    pub(crate) parent: UsedFieldIdx,
    /// Split field code.
    pub(crate) field: FieldCode,
}

/// Contiguous kind bucket span inside a flat `KindBucketsPlan`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct KindGroupSpan {
    /// Syntax kind or tag key.
    pub(crate) key: KindCodeKey,
    /// Slice span inside `KindBucketsPlan::entries_flat`.
    pub(crate) span: EntrySpan,
}

/// Scheduled kind bucket slot awaiting assembly into a `KindLut`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PendingKindSlot {
    /// Syntax kind or tag key.
    pub(crate) key: KindCodeKey,
    /// Result slot holding the compiled child `TrieId`.
    pub(crate) slot: ResultSlot,
}

/// Planned `KindLut`-backed split node kind.
#[derive(Clone, Copy, Debug)]
pub(crate) enum KindLutOp {
    /// `SplitKey::Tag`.
    Tag,
    /// `SplitKey::ParentKind`.
    ParentKind,
    /// `TrieNode::Parent` ascent with `steps` hops.
    ParentAscend(ParentSteps),
    /// `TrieNode::ChildKind`.
    ChildKind,
}

/// Tracks whether dispatch-trie construction has ascended above the root node via `TrieNode::Parent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TrieAscent {
    /// Inspecting the root node itself or descending strictly below it.
    AtOrBelowRoot,
    /// Ascended to an enclosing parent/ancestor; downward multi-valued field and `ChildKind` scans are forbidden.
    AscendedParent,
}

/// Optional borrowed word slice representing a shape's text/op set.
pub(crate) enum TextSet<'a> {
    /// Shape does not carry a single finite text/op set.
    Absent,
    /// Borrowed slice of accepted byte words.
    Set(WordSlice<'a>),
}

/// Optional borrowed direct positive parent edge metadata for trie dispatch.
pub(crate) enum ParentKinds<'a> {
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
pub(crate) enum ParentTarget<'a> {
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
#[derive(Clone, Copy, Debug)]
pub(crate) enum FieldPick {
    /// No field code is eligible for splitting.
    Absent,
    /// Selected field code.
    Field(FieldCode),
}

/// Heuristic score ranking candidate field codes for trie splitting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct FieldScore {
    /// Whether clauses on this field constrain text/op.
    pub(crate) has_text: CostBucket,
    /// Whether clauses on this field constrain tags or first-byte masks.
    pub(crate) has_tag_or_fb: CostBucket,
    /// Whether clauses on this field carry nested sub-edges.
    pub(crate) has_sub: CostBucket,
    /// Number of active clauses constraining this field.
    pub(crate) count: Count,
}

/// Heuristic priority ranking sibling `DagFieldEdge` candidates on the same field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct EdgeRank {
    /// Whether the child carries an exact text/op/fact atom.
    pub(crate) has_exact: CostBucket,
    /// Whether the child carries any `DagAtom`.
    pub(crate) has_atom: CostBucket,
    /// Whether the child carries nested edges.
    pub(crate) has_sub: CostBucket,
    /// Total `DagAtom` count on the child.
    pub(crate) atom_count: Count,
    /// Total `DagFieldEdge` count on the child.
    pub(crate) field_count: Count,
}

/// Frequency and rarity score ranking candidate `HasByte` bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ByteScore {
    /// Number of entries requiring this byte.
    pub(crate) count: TrieByteFreq,
    /// Heuristic byte rarity rank.
    pub(crate) rarity: RarityScore,
}

/// Score ranking candidate 1- to 4-step parent ascent depths.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ParentAscendScore {
    /// Entries whose ascended parent target exposes a strong discriminator.
    pub(crate) discriminated: Count,
    /// Total entries eligible for this parent ascent depth.
    pub(crate) total: Count,
    /// Ascent hop depth tie-breaker.
    pub(crate) steps: ParentSteps,
}

/// Keyed-value split dimension supported by dispatch-trie branch tables.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SplitKind {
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

/// Negated-set split dimension supported by `plan_not_in_split`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NotInSplitKind {
    /// Negated exact source-text set (`exclude_source_one_of`).
    Text,
    /// Negated exact `StaticName` fact set (`not in` / `!=`).
    StaticName,
    /// Negated exact `StringDecoded` fact set (`not in` / `!=`).
    StringDecoded,
}

/// Tracks which direct field edges bind a given capture slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EdgeSlotOwner {
    /// Bound by a single direct edge at this ordinal.
    Single(Count),
    /// Bound by two or more distinct direct edges.
    Multiple,
}

/// Lookup outcome when searching an active `ShapeIr`'s unconsumed `DagAtom`s.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AtomBitLookup {
    /// No unconsumed `DagAtom` matched the query.
    Absent,
    /// First matching unconsumed `DagAtom` index (`0..64`).
    Bit(AtomSlotIdx),
}

/// Outcome of checking whether an entry carries a `FactZero(property)` test.
#[derive(Clone, Copy, Debug)]
pub(crate) enum FactZeroPick {
    /// Entry has no zero-check on this property.
    Absent,
    /// Entry carries `DagAtom::FactZero(property)` at `bit`.
    Atom(AtomSlotIdx),
    /// Passthrough / ascended-parent filter match.
    Raw,
}

/// Extracted single-tag constraint for `plan_tag_split`.
#[derive(Clone, Copy, Debug)]
pub(crate) enum TagPick {
    /// Entry has no single-tag constraint.
    Absent,
    /// Entry carries `DagAtom::Tag(tag)` at `bit`.
    Atom {
        /// Atom bit ordinal.
        bit: AtomSlotIdx,
        /// Required tag kind code.
        tag: KindBits,
    },
    /// Passthrough / ascended-parent filter match.
    Raw(KindBits),
}

/// Extracted immediate-parent kind constraint for `plan_parent_kind_split`.
#[derive(Clone, Copy)]
pub(crate) enum ParentKindPick<'a> {
    /// Entry has no narrow immediate-parent kind constraint.
    Absent,
    /// Entry carries `DagAtom::ParentKindOnly(kinds)` at `bit`.
    Atom {
        /// Atom bit ordinal.
        bit: AtomSlotIdx,
        /// Allowed immediate-parent syntax kinds.
        kinds: &'a [KindBits],
    },
    /// Non-empty parent edge filter hint.
    Hint(&'a [KindBits]),
}

/// Extracted narrow direct child kinds plus optional `ClosedChildScan` atom bit.
#[derive(Clone, Copy)]
pub(crate) enum ChildKindPick<'a> {
    /// Entry has no narrow positive direct child edge.
    Absent,
    /// Narrow direct child kinds plus optional `DagAtom::ClosedChildScan` bit (`NO_CHILD_KIND_ATOM` if filter-only).
    Found {
        /// Allowed narrow child kinds.
        kinds: &'a [KindBits],
        /// Optional atom bit discharged by taking this branch.
        atom_bit: AtomSlotIdx,
    },
}

/// Extracted canonical excluded word slice paired with an optional `DagAtom` bit.
#[derive(Clone, Copy, Debug)]
pub(crate) enum NotInPick<'a> {
    /// Entry has no `NotIn` constraint for this dimension.
    Absent,
    /// Entry matched a `DagAtom` at `bit`.
    Atom {
        /// Atom bit ordinal.
        bit: AtomSlotIdx,
        /// Borrowed excluded byte words.
        words: KeyWordSlice<'a>,
    },
    /// Passthrough / ascended-parent filter match.
    Raw(KeyWordSlice<'a>),
}

/// Most frequent unconsumed `ScopedGuards` mask across active entries.
#[derive(Clone, Copy, Debug)]
pub(crate) enum BestScopedGuards {
    /// No active entry has an unconsumed `ScopedGuards` atom.
    Absent,
    /// Most frequent guard mask and its entry count.
    Found {
        /// Winning guard mask.
        guards: ClauseScopedGuards,
        /// Number of active entries matching `guards`.
        count: Count,
    },
}

/// Closed typed predicate selector for searching a node's unconsumed `DagAtom`s.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AtomQuery {
    /// Any `DagAtom::ScopedGuards`.
    ScopedGuards,
    /// Exact `DagAtom::ScopedGuards` match.
    ScopedGuardsExact(ClauseScopedGuards),
    /// Any `DagAtom::Tag`.
    Tag,
    /// Exact text/op/fact atom corresponding to `SplitKind`.
    ExactSplit(SplitKind),
    /// Zero-valued numeric syntax fact atom.
    FactZero(SyntaxProperty),
    /// Negated exact word-set atom corresponding to `NotInSplitKind`.
    NotIn(NotInSplitKind),
    /// Positive `DagAtom::FactRegex`.
    FactRegexMatch,
    /// Negative `DagAtom::FactRegex`.
    FactRegexExclude,
    /// Positive `DagAtom::SourcePrefix` or `DagAtom::SourceRegex`.
    TextRegexMatch,
    /// Negative `DagAtom::SourcePrefix` or `DagAtom::SourceRegex`.
    TextRegexExclude,
    /// Any `DagAtom::ParentKindOnly`.
    ParentKindOnly,
    /// Exact `DagAtom::AbsentField`.
    AbsentField(FieldCode),
}

/// Parameters specifying a zero-valued fact split node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FactZeroSpec {
    /// Syntax property tested for equality with zero.
    pub(crate) property: SyntaxProperty,
    /// `used_mask` bit marking this split as consumed.
    pub(crate) used_bit: TrieMask,
}

/// Parameters specifying a `FactRegex` or `TextRegex` split pass (positive or negative).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RegexSplitSpec {
    /// Atom query selecting matching polarity.
    pub(crate) query: AtomQuery,
    /// `used_mask` bit marking this split as consumed.
    pub(crate) used_bit: TrieMask,
    /// Polarity stored in the emitted regex split node.
    pub(crate) expect_match: Flag,
}

/// Parameters specifying a `ChildFactScan` split pass (exists or absent).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ChildScanSpec {
    /// `used_mask` bit marking this split as consumed.
    pub(crate) used_bit: TrieMask,
    /// Polarity stored in the emitted `ChildFactScanData`.
    pub(crate) expect_exists: Flag,
}

/// Zero-allocation borrowed deterministic key for deduplicating `CompiledRegex` predicates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum RegexKey<'a> {
    /// `CompiledRegex::StartsWith`.
    StartsWith(KeyByteSlice<'a>),
    /// `CompiledRegex::EndsWith`.
    EndsWith(KeyByteSlice<'a>),
    /// `CompiledRegex::ExactOneOf`.
    ExactOneOf(KeyWordSlice<'a>),
    /// `CompiledRegex::SingleByteClass`.
    SingleByteClass(KeyAsciiMask),
    /// `CompiledRegex::PrefixAsciiClass`.
    PrefixAsciiClass {
        /// Literal byte prefix.
        prefix: KeyByteSlice<'a>,
        /// ASCII byte class mask.
        class: KeyAsciiMask,
        /// Minimum class repetitions.
        min_rep: KeyMinRep,
    },
    /// `CompiledRegex::AnyAsciiOrWords`.
    AnyAsciiOrWords {
        /// ASCII byte class mask.
        mask: KeyAsciiMask,
        /// Accepted fallback words.
        words: KeyWordSlice<'a>,
    },
    /// `CompiledRegex::StartsWithOneOf`.
    StartsWithOneOf(KeyWordSlice<'a>),
    /// `CompiledRegex::Full` keyed by raw UTF-8 pattern bytes.
    Full(KeyByteSlice<'a>),
}

/// Zero-allocation borrowed key for a `CompiledFactConst`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum FactConstKey<'a> {
    /// Exact byte slice (or empty for non-textual numbers).
    Bytes(KeyByteSlice<'a>),
    /// Exact byte-slice set.
    ByteSet(KeyWordSlice<'a>),
    /// Lowercased ASCII byte slice.
    BytesCi(KeyByteSlice<'a>),
    /// Lowercased ASCII byte-slice set.
    ByteSetCi(KeyWordSlice<'a>),
    /// Regex/affix predicate.
    Regex(RegexKey<'a>),
}

/// Zero-allocation borrowed key for a `ChildScanFact`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum ChildScanFactKey<'a> {
    /// Kind-only child scan.
    Any,
    /// Borrowed-text fact predicate.
    Borrowed {
        /// Syntax property tested.
        property: SyntaxProperty,
        /// Comparison operator ordinal.
        op: ComparisonCode,
        /// Canonical constant key.
        constant: FactConstKey<'a>,
    },
}

/// Zero-allocation borrowed deduplication key for shared `FactRegex` splits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct FactRegexKey<'a> {
    /// Syntax property tested.
    pub(crate) property: SyntaxProperty,
    /// Canonical regex key.
    pub(crate) pattern: RegexKey<'a>,
}

/// Zero-allocation borrowed deduplication key for shared `ChildFactScan` splits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct ChildScanKey<'a> {
    /// Target syntax kinds.
    pub(crate) kinds: KeyKindSlice<'a>,
    /// Canonical optional fact predicate key.
    pub(crate) fact: ChildScanFactKey<'a>,
}

/// `Copy` split-history context stored on iterative worklist frames.
#[derive(Clone, Copy)]
pub(crate) struct OwnedBuildCtx {
    /// Current trie depth.
    pub(crate) depth: TrieDepth,
    /// Current runtime `DagTrail` length.
    pub(crate) trail_len: TrailSlot,
    /// Split dimensions already used at the current shape level.
    pub(crate) used_mask: TrieMask,
    /// Split dimensions already used at the root shape level.
    pub(crate) root_used_mask: TrieMask,
    /// Head of the parent-linked `used_fields` chain at the current shape level.
    pub(crate) used_fields_head: UsedFieldIdx,
    /// Head of the parent-linked `used_fields` chain at the root shape level.
    pub(crate) root_used_fields_head: UsedFieldIdx,
    /// Number of root-level fields already split (`0..=3` tracked for reset gating).
    pub(crate) root_used_fields_len: SmallListLen,
    /// Bytes already split via `HasByte` along this path.
    pub(crate) used_bytes: UsedByteList,
    /// Exclusive upper bound on grammar kind codes.
    pub(crate) max_kind: Count,
    /// Mask of node-only grammar kinds.
    pub(crate) node_kinds: KindMask,
    /// Provider multi-valued field contract.
    pub(crate) multi_valued_fields: MultiValuedFields,
    /// Provider binding-target source representation.
    pub(crate) binding_target_source: BindingTargetSource,
    /// Raised while inside any repeated/multi-valued field descent path from root.
    pub(crate) in_multi_field: Flag,
    /// Raised once traversal passed a multi-branch `ChildKind` split.
    pub(crate) after_child_kind: Flag,
    /// Tracks whether traversal has ascended to a parent/ancestor node above root.
    pub(crate) ascent: TrieAscent,
}

/// Derived child, fallback, and through contexts produced when scheduling a `Field` split.
#[derive(Clone, Copy)]
pub(crate) struct FieldChildCtxs {
    /// Context for direct child field subtrees.
    pub(crate) child_ctx: OwnedBuildCtx,
    /// Context for absent, multi-only, and wildcard sibling branches.
    pub(crate) fb_ctx: OwnedBuildCtx,
    /// Context for through-wrapped child subtrees.
    pub(crate) through_ctx: OwnedBuildCtx,
}

/// Deduplicated 128-entry ASCII lookup table paired with its bucket spans.
pub(crate) struct FirstByteLutSpans {
    /// 128-entry ASCII slot table.
    pub(crate) lut: FirstByteLut,
    /// Deduplicated bucket spans (`len <= 255`).
    pub(crate) bucket_spans: Vec<EntrySpan>,
}
