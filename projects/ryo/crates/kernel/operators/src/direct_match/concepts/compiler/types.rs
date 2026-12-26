//! Passive intermediate work data for pack compilation (zero inherent impls, zero dependencies).

use crate::direct_match::concepts::vm_ir::schema::{
    CompiledFactConst, CompiledJoinTest, CompiledRegex, EdgeId, JoinAffix, RequiredNeedle, TrieId,
    TrieNode, VmOp,
};
use crate::direct_match::schema::{
    BaseAdmitState, ClauseId, CompiledClause, CompiledEdge, CompiledOrGroup, CompiledShape,
    FileGuardGroup, MaxByteOffset, RuleOrdinal, ScreenId,
};
use regex_syntax::hir::ClassUnicode;
use ryo_language::{Count, FieldCode, Flag, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{Comparison, MatchProperty};

#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CompilerText(pub(super) Box<str>);

#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CompilerString(pub(super) String);

#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CompilerStr<'a>(pub(super) &'a str);

#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ByteSliceRef<'a>(pub(super) &'a [u8]);

#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct ByteBox(pub(super) Box<[u8]>);

#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ByteBuf(pub(super) Vec<u8>);

#[repr(transparent)]
#[derive(Clone, Copy, Debug)]
pub(super) struct WordSlice<'a>(pub(super) &'a [Box<[u8]>]);

#[repr(transparent)]
#[derive(Clone, Debug)]
pub(super) struct WordList(pub(super) Box<[Box<[u8]>]>);

#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FirstByteMask(pub(super) [u64; 2]);

#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FourWordMask(pub(super) [u64; 4]);

#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct KindCodeKey(pub(super) u16);

#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct CompilerByte(pub(super) u8);

#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct RarityScore(pub(super) u8);

#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TrieMask(pub(super) u16);

#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct TrieDepth(pub(super) u8);

#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct VmReg(pub(super) u8);

#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct FactRank(pub(super) u8);

#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct CostBucket(pub(super) u8);

#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct PrimaryTier(pub(super) u8);

#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ClauseU16(pub(super) u16);

#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct ClauseIdSet(pub(super) Vec<u16>);

pub(super) enum CommentSpec {
    Absent,
    Defined {
        directive: CompilerText,
        entry: CompilerText,
    },
}

#[derive(PartialEq, Eq)]
pub(super) enum RegexScreenSpec {
    Pattern(CompilerText),
    AsciiCaseInsensitive(ByteBox),
    AsciiCaseInsensitiveStaticName(Box<[ByteBox]>),
}

pub(super) struct PackState {
    pub(super) needles: Vec<ByteBox>,
    pub(super) regexes: Vec<RegexScreenSpec>,
    pub(super) comment_spec: CommentSpec,
    pub(super) next_edge: EdgeId,
}

pub(super) struct ShapeCtx<'a> {
    pub(super) pack: &'a mut PackState,
    pub(super) max_kind: Count,
    pub(super) needs_tokens: Flag,
    pub(super) needs_cfg: Flag,
    pub(super) literal_groups: Vec<Box<[ScreenId]>>,
    pub(super) regex_ids: Vec<ScreenId>,
    pub(super) uses_index: Flag,
    pub(super) has_window: Flag,
    pub(super) needs_anc_capture: Flag,
}

pub(super) struct DraftClause {
    pub(super) clause: CompiledClause,
    pub(super) root: CompiledShape,
    pub(super) max_end: MaxByteOffset,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct PrimarySortKey {
    pub(super) tier: PrimaryTier,
    pub(super) kind: KindCodeKey,
    pub(super) rule: RuleOrdinal,
    pub(super) clause_in_rule: Count,
}

pub(super) struct OrGroupSplit {
    pub(super) file_or_groups: Vec<CompiledOrGroup>,
    pub(super) or_groups: Vec<CompiledOrGroup>,
}

pub(super) struct NeedlesAndMask {
    pub(super) root_needs_tokens: Flag,
    pub(super) first_byte: FirstByteMask,
}

pub(super) struct AdmitTables {
    pub(super) file_guard_groups: Box<[FileGuardGroup]>,
    pub(super) screened_clauses: Box<[ClauseId]>,
    pub(super) base_admit: BaseAdmitState,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum EdgeCostTier {
    PureNodeGuard = 0,
    SelectiveNodeField = 1,
    KeyedSibling = 2,
    GeneralNodeField = 3,
    AncestorGuard = 4,
    UnkeyedSibling = 5,
    TokenScan = 6,
    SelectiveDescendantScan = 7,
    DescendantScan = 8,
    StreamingAncestor = 9,
    AbsentDescendantGuard = 10,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct EdgeOrderKey {
    pub(super) cap_bucket: CostBucket,
    pub(super) tier: EdgeCostTier,
    pub(super) original: Count,
}

#[derive(Clone, Copy)]
pub(super) enum BestEdge {
    None,
    Pick { idx: Count, key: EdgeOrderKey },
}

pub(super) enum EdgeSlot {
    Empty,
    Edge(CompiledEdge),
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ValidateEdgeKey {
    pub(super) cap: Count,
    pub(super) axis: Count,
    pub(super) original: Count,
}

#[derive(Clone, Copy)]
pub(super) enum BestEdgePick {
    None,
    Pick { idx: Count, key: ValidateEdgeKey },
}

#[derive(Clone, Copy)]
pub(super) struct NeedleBytes {
    pub(super) a: CompilerByte,
    pub(super) b: CompilerByte,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct NeedlePairRank {
    pub(super) kind: CostBucket,
    pub(super) score: KindCodeKey,
}

#[derive(Clone, Copy)]
pub(super) enum NeedlePairChoice {
    Absent,
    Pair {
        bytes: NeedleBytes,
        rank: NeedlePairRank,
    },
}

#[derive(Clone, Copy)]
pub(super) enum EdgeRank {
    Unranked,
    At(Count),
}

#[derive(Clone, Copy)]
pub(super) struct SlotRankEntry {
    pub(super) slot: Count,
    pub(super) rank: EdgeRank,
}

pub(super) enum JoinSide {
    Absent,
    Side {
        slot: Count,
        prop: MatchProperty,
        affix: JoinAffix,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct SlotProp {
    pub(super) slot: Count,
    pub(super) prop: MatchProperty,
}

#[derive(Clone, Copy)]
pub(super) struct EqEdge {
    pub(super) left: SlotProp,
    pub(super) right: SlotProp,
}

#[derive(Clone, Copy)]
pub(super) struct GroupMember {
    pub(super) rank: Count,
    pub(super) slot: Count,
    pub(super) prop: MatchProperty,
}

pub(super) enum ShapeSlotMut<'a> {
    Absent,
    Found(&'a mut CompiledShape),
}

pub(super) enum ByteSetChoice {
    Absent,
    Set(WordList),
}

pub(super) enum FieldIndexCmp {
    Absent,
    Found {
        slot: Count,
        operator: Comparison,
        expected: Count,
    },
}

pub(super) enum FactConstMatch {
    Absent,
    Found {
        slot: Count,
        property: SyntaxProperty,
        operator: Comparison,
        expected: CompiledFactConst,
    },
}

pub(super) enum UnicodeClass<'a> {
    Absent,
    Found(&'a ClassUnicode),
}

pub(super) enum LitAlts {
    Absent,
    Alts(Vec<ByteBox>),
}

pub(super) enum CiAsciiWord {
    Absent,
    Word(ByteBox),
}

pub(super) enum FirstByteStep {
    Unbounded,
    Exact { mask: FirstByteMask, nullable: Flag },
}

#[derive(Clone, Copy)]
pub(super) enum ScreenRemap {
    Unmapped,
    Mapped(ScreenId),
}

pub(super) enum QualScreenWord<'a> {
    Skip,
    Word(ByteSliceRef<'a>),
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct NeedleScore {
    pub(super) single: Count,
    pub(super) min_len: Count,
    pub(super) min_rarity: RarityScore,
    pub(super) inv_count: Count,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct GroupScore {
    pub(super) min_len: Count,
    pub(super) bonus: Count,
    pub(super) min_rarity: RarityScore,
    pub(super) inv_count: Count,
}

#[derive(Clone, Copy)]
pub(super) struct ChunkItem<'a> {
    pub(super) bytes: ByteSliceRef<'a>,
    pub(super) id: ScreenId,
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct ProvenFacts(pub(super) u8);

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct ProvenEdges(pub(super) u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PendingChildSplit {
    Tag,
    Text,
    Op,
    StaticName,
    QualifiedName,
    BindingState,
    BindingAccess,
    BindingKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ActiveFieldEdge {
    None,
    Pending {
        edge_idx: Count,
        split: PendingChildSplit,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ChildSingleTest {
    None,
    One(PendingChildSplit),
    Other,
}

pub(super) enum FieldTargetEdge<'a> {
    Absent,
    Found {
        edge_idx: Count,
        target: &'a CompiledShape,
    },
}

#[derive(Clone, Copy)]
pub(super) enum AbsentFieldEdge {
    Absent,
    Found(Count),
}

pub(super) struct BuiltTries {
    pub(super) arena: Vec<TrieNode>,
    pub(super) kind_tries: Box<[TrieId]>,
    pub(super) exclude_kind_tries: Box<[TrieId]>,
    pub(super) fully_text_indexed: Box<[Flag]>,
    pub(super) proven_parent: Box<[Flag]>,
    pub(super) proven_facts: Box<[ProvenFacts]>,
    pub(super) proven_edges: Box<[ProvenEdges]>,
}

#[derive(Clone, Copy)]
pub(super) struct Entry<'a> {
    pub(super) cid: ClauseU16,
    pub(super) root: &'a CompiledShape,
    pub(super) shape: &'a CompiledShape,
    pub(super) text_or_op: Flag,
    pub(super) parent_proven: Flag,
    pub(super) proven_facts: ProvenFacts,
    pub(super) proven_edges: ProvenEdges,
    pub(super) active_field: ActiveFieldEdge,
}

#[derive(Clone, Copy)]
pub(super) struct BuildCtx<'a> {
    pub(super) depth: TrieDepth,
    pub(super) used_mask: TrieMask,
    pub(super) used_fields: &'a [FieldCode],
    pub(super) root_used_fields: &'a [FieldCode],
    pub(super) used_bytes: &'a [CompilerByte],
    pub(super) max_kind: Count,
}

pub(super) struct TrieBuildState {
    pub(super) arena: Vec<TrieNode>,
    pub(super) fully_text_indexed: Vec<Flag>,
    pub(super) non_text_path: Vec<Flag>,
    pub(super) proven_parent: Vec<Flag>,
    pub(super) non_parent_path: Vec<Flag>,
    pub(super) seen_leaf: Vec<Flag>,
    pub(super) proven_facts: Vec<ProvenFacts>,
    pub(super) proven_edges: Vec<ProvenEdges>,
}

pub(super) enum TextSet<'a> {
    Absent,
    Set(WordSlice<'a>),
}

pub(super) enum ParentKinds<'a> {
    Absent,
    Kinds(&'a [KindBits]),
}

pub(super) enum ShapeRef<'a> {
    Absent,
    Found(&'a CompiledShape),
}

#[derive(Clone, Copy)]
pub(super) enum FieldPick {
    Absent,
    Field(FieldCode),
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct FieldScore {
    pub(super) has_text: CostBucket,
    pub(super) has_tag_or_fb: CostBucket,
    pub(super) has_sub: CostBucket,
    pub(super) count: Count,
}

pub(super) enum ExactRegexPick {
    Absent,
    Fast(CompiledRegex),
}

#[derive(Clone, Copy)]
pub(super) enum TrieChoice {
    Unbuilt,
    Built(TrieId),
}

pub(super) enum EdgeRef<'a> {
    Absent,
    Found(&'a CompiledEdge),
}

pub(super) struct KindBucket<'a> {
    pub(super) key: KindCodeKey,
    pub(super) entries: Vec<Entry<'a>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SplitKind {
    Text,
    Op,
    StaticName,
    QualifiedName,
    BindingState,
    BindingAccess,
    BindingKind,
}

pub(super) struct VmBuilder {
    pub(super) ops: Vec<VmOp>,
    pub(super) joins: Vec<CompiledJoinTest>,
    pub(super) needles: Vec<Box<[RequiredNeedle]>>,
    pub(super) max_slots: Count,
    pub(super) track_anc_all: Flag,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum VmRootStep {
    Root,
    Nested,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ExportCaps {
    Probe,
    Export,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TokenScopeNeed {
    Filtered,
    SignificantOnly,
    All,
}
