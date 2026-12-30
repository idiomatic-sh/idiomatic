//! Pure data shapes for pack-wide screening catalogs, admission tables, and scoped guards.

use super::types::{
    ChunkItem, GroupScore, RegexScreenSpec, ScopedGuardBit, ScopedGuardKey, ScreenRemap,
};
use crate::direct_match::concepts::binding_root::schema::BindingRootClause;
use crate::direct_match::concepts::compiler_shape::types::{
    ByteBox, CompilerByte, CompilerBytes, CompilerStr, CompilerString, CompilerText, FirstByteMask,
    MaskWord, RarityScore,
};
use crate::direct_match::concepts::program_ir::schema::{
    BaseAdmitState, ClauseScopedGuards, CompactNodeScreen, CompactTokenScreen, CompiledEdge,
    CompiledShape, FileGuardGroup, FlatLitClause, FlatRegexClause, ScreenedClauseDelta,
    ScreenedClauseMeta, TrieWordMask,
};
use crate::direct_match::concepts::screen_ir::schema::{
    ChunkSlot, CiLiteralChunk, LiteralChunk, LiteralLane, ScreenId,
};
use crate::direct_match::concepts::vm_ir::schema::{
    BitWord, ClauseId, DescendBits, KindFlagBits, KindTokCount, RequiredNeedle,
};
use crate::direct_match::concepts::vm_search::schema::CompiledByteRegex;
use crate::direct_match::concepts::vm_trie::schema::ClauseSet;
use crate::direct_match::schema::{CompiledClause, ScopedAncestorGuard};
use regex_syntax::hir::{Capture, Hir, Repetition};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{Count, Flag, KindBits};
use std::collections::BTreeSet;

/// Hash-indexed literal screening needle catalog (passive data container).
pub(crate) struct NeedleCatalog {
    /// Interned needles in insertion order.
    pub(crate) items: Vec<ByteBox>,
    /// Lookup index mapping needle bytes to interned `ScreenId`.
    pub(crate) index: FxHashMap<ByteBox, ScreenId>,
}

/// Pack-wide deduplicated catalog of hoisted closed ancestor guards (`0..64`).
pub(crate) struct ScopedGuardCatalog {
    /// Compiled scoped ancestor guards indexed by dense bit position (`0..64`).
    pub(crate) guards: Vec<ScopedAncestorGuard>,
    /// Structural deduplication map from canonical key to guard bit ordinal.
    pub(crate) dedup: FxHashMap<ScopedGuardKey, ScopedGuardBit>,
}

/// Compiled file-guard groups and initial clause admission bitsets.
pub(crate) struct AdmitTables {
    /// Deduplicated file-level guard groups.
    pub(crate) file_guard_groups: Box<[FileGuardGroup]>,
    /// Base admission masks before file-specific screening runs.
    pub(crate) base_admit: BaseAdmitState,
}

/// Borrowed static-name segment key for O(1) hash deduplication.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct StaticSegKey<'a>(
    /// Borrowed contiguous ASCII segment bytes.
    pub(crate) &'a [u8],
);

/// Hash key over the 16 words of a `DescendBits` mask for O(1) deduplication.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct DescendKey(
    /// Raw 16-word descent bitmask.
    pub(crate) [u64; 16],
);

/// Deduplication key wrapping a normalized directory prefix path.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct DirPrefixKey(
    /// Slash-terminated directory prefix.
    pub(crate) Box<str>,
);

/// Starting sub-chunk state index for a compiled literal Teddy chunk.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SubStateBase(
    /// Starting 8-needle sub-chunk slot offset.
    pub(crate) u32,
);

/// Compact 16-bit clause ordinal stored in tree-screen and metadata records.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ClauseSlotU16(
    /// Zero-based 16-bit clause slot.
    pub(crate) u16,
);

/// Compact 32-bit dispatch trie node ordinal.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TrieNodeId32(
    /// Zero-based trie node index.
    pub(crate) u32,
);

/// Zero-based 64-bit word index into a `ClauseSet` or bitset array.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WordIndexU16(
    /// Raw 16-bit word ordinal.
    pub(crate) u16,
);

/// First four 64-bit words of a compact syntax kind bitmask (`0..256`).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CompactKindWords(
    /// Low 256 kind bits packed into four 64-bit words.
    pub(crate) [u64; 4],
);

/// Deterministic non-zero 64-bit FNV-1a program identity digest.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ProgramIdHash(
    /// Raw 64-bit hash value.
    pub(crate) u64,
);

/// Reusable byte vector buffer for prefix extraction without bare integer signatures.
#[repr(transparent)]
pub(crate) struct ByteVecBuf(
    /// Underlying mutable byte buffer.
    pub(crate) Vec<u8>,
);

/// Reusable vector of boxed byte words for decoded-string screen group assembly.
#[repr(transparent)]
pub(crate) struct DecodedWordBuf(
    /// Underlying owned byte-word buffer.
    pub(crate) Vec<Box<[u8]>>,
);

/// Packed clause presence bitset words (`Box<[u64]>`).
#[repr(transparent)]
pub(crate) struct WordBitset(
    /// Underlying boxed 64-bit bitset words.
    pub(crate) Box<[u64]>,
);

/// Dense `cid -> slot` lookup array (`Box<[u16]>`, `u16::MAX` when absent).
#[repr(transparent)]
pub(crate) struct SlotMapU16(
    /// Underlying boxed 16-bit slot map.
    pub(crate) Box<[u16]>,
);

/// Mutable bitset words for base-admitted clause accumulation (`Vec<u64>`).
#[repr(transparent)]
pub(crate) struct ClauseBitWords(
    /// Underlying mutable 64-bit bitset words.
    pub(crate) Vec<u64>,
);

/// Flattened `(start, len)` literal-group span buffer (`Vec<(u32, u16)>`).
#[repr(transparent)]
pub(crate) struct FlatLitSpans(
    /// Underlying `(group_start, group_len)` spans.
    pub(crate) Vec<(u32, u16)>,
);

/// Flattened 32-bit screen identifier buffer (`Vec<u32>`).
#[repr(transparent)]
pub(crate) struct FlatScreenIds(
    /// Underlying 32-bit screen IDs.
    pub(crate) Vec<u32>,
);

/// Concatenated 16-bit delta kind code buffer (`Vec<u16>`).
#[repr(transparent)]
pub(crate) struct DeltaKindCodes(
    /// Underlying 16-bit kind codes.
    pub(crate) Vec<u16>,
);

/// Per-kind bitmasks of hoisted scoped ancestor guards (`Box<[u64]>`).
#[repr(transparent)]
pub(crate) struct ScopedGuardKindMasks(
    /// Underlying boxed per-kind 64-bit guard masks.
    pub(crate) Box<[u64]>,
);

/// Mutable literal-screen buffer bundling pack needle catalog and clause literal groups.
pub(crate) struct LiteralScreenBuf<'a> {
    /// Pack-wide literal needle catalog.
    pub(crate) needles: &'a mut NeedleCatalog,
    /// Per-clause literal screen groups buffer.
    pub(crate) groups: &'a mut Vec<Box<[ScreenId]>>,
}

/// Mutable literal-and-regex screen buffer bundling pack catalogs and clause ID buffers.
pub(crate) struct ShapeScreenBuf<'a> {
    /// Pack-wide literal needle catalog.
    pub(crate) needles: &'a mut NeedleCatalog,
    /// Per-clause literal screen groups buffer.
    pub(crate) groups: &'a mut Vec<Box<[ScreenId]>>,
    /// Pack-wide regex/CI screen specification list.
    pub(crate) regexes: &'a mut Vec<RegexScreenSpec>,
    /// Per-clause regex screen IDs buffer.
    pub(crate) regex_ids: &'a mut Vec<ScreenId>,
}

/// Precomputed pattern slice, IDs, max pattern length, and local-all bitmask for one chunk.
pub(crate) struct PreparedChunk<'a> {
    /// Sorted pattern byte slices fed to Aho-Corasick.
    pub(crate) pats: Vec<CompilerBytes<'a>>,
    /// Mask of all local pattern bits in this chunk.
    pub(crate) local_all: MaskWord,
    /// Longest pattern byte length in this chunk (sorted longest-first).
    pub(crate) max_pat_len: Count,
    /// Interned screening IDs corresponding to `pats`.
    pub(crate) ids: Box<[ScreenId]>,
}

/// Compiled case-insensitive Aho-Corasick chunks and per-word chunk ownership index.
pub(crate) struct CiChunks {
    /// Compiled case-insensitive multi-needle chunks.
    pub(crate) chunks: Box<[CiLiteralChunk]>,
    /// Maps each CI word ordinal to the chunk index that owns it.
    pub(crate) word_chunk: Box<[ChunkSlot]>,
}

/// Safe verbatim segment extracted from a `StaticName` literal for pre-parse screening.
pub(crate) enum StaticScreenSegment<'a> {
    /// No safe high-value contiguous ASCII segment exists.
    Skip,
    /// Contiguous ASCII segment free of quotes, dots, and ASCII whitespace.
    Word(CompilerBytes<'a>),
}

/// Heuristic ranking score for candidate `StaticName` verbatim segments.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct StaticSegScore {
    /// Byte length of the candidate segment.
    pub(crate) len: Count,
    /// Maximum byte rarity score across the candidate segment.
    pub(crate) rarity: RarityScore,
}

/// Safe deduplicated segment list extracted from a `StaticName` byte-set literal.
pub(crate) enum SafeStaticSegmentSet {
    /// At least one alternative lacked a safe segment, or the set was empty/oversized.
    Skip,
    /// Safe contiguous ASCII segments covering every alternative in the set.
    Words(Vec<ByteBox>),
}

/// Reusable scratch state deduplicating rare punctuation bytes and words for `StringDecoded`.
pub(crate) struct RareDecodedBuf {
    /// 128-bit ASCII deduplication bitmask.
    pub(crate) seen_mask: FirstByteMask,
    /// Collected deduplicated rare punctuation bytes.
    pub(crate) rares: Vec<CompilerByte>,
    /// Reusable buffer of boxed byte words emitted as a literal screen group.
    pub(crate) words: DecodedWordBuf,
}

/// Result of attempting to extract a mandatory directory prefix from a clause's file guards.
pub(crate) enum DirPrefix {
    /// Every file matching this clause lies under the given slash-terminated prefix.
    Prefix(CompilerText),
    /// No constant directory prefix can be proven for this clause.
    Unrestricted,
}

/// Borrowed slash-terminated directory prefix extracted from a file path string.
pub(crate) enum DirSlice<'a> {
    /// Path contained no directory separator.
    Absent,
    /// Slash-terminated directory prefix slice.
    Found(CompilerStr<'a>),
}

/// Result of parsing a positive regex's HIR for needle and screen extraction.
pub(crate) enum ParsedHir {
    /// Pattern parsed cleanly into an HIR tree.
    Parsed(Hir),
    /// Pattern could not be parsed by `regex_syntax`.
    Unparsed,
}

/// Compiled positive regex paired with its extracted required byte needles.
pub(crate) struct CompiledPosRegex {
    /// Compiled byte regex for runtime evaluation.
    pub(crate) regex: CompiledByteRegex,
    /// Required byte needles extracted from the pattern HIR.
    pub(crate) needles: Vec<RequiredNeedle>,
}

/// Compiled positive regex together with its optional parsed HIR tree.
pub(crate) struct CompiledPosRegexHir {
    /// Compiled byte regex and required byte needles.
    pub(crate) compiled: CompiledPosRegex,
    /// Parsed HIR when `regex_syntax::parse` succeeded.
    pub(crate) parsed: ParsedHir,
}

/// Worklist step for iterative anchor stripping over an HIR tree.
pub(crate) enum StripTask {
    /// Inspect an HIR node and queue its children.
    Visit(Hir),
    /// Reassemble a repetition node from the top of the result stack.
    BuildRepetition(Repetition),
    /// Reassemble a capture node from the top of the result stack.
    BuildCapture(Capture),
    /// Reassemble a concatenation of the top `Count` results.
    BuildConcat(Count),
    /// Reassemble an alternation of the top `Count` results.
    BuildAlternation(Count),
}

/// Candidate slot tracked during single-pass top-2 literal group selection.
#[derive(Clone, Copy, Debug)]
pub(crate) enum BestGroupSlot {
    /// No eligible group observed yet.
    Empty,
    /// Best eligible group index and score observed so far.
    At {
        /// Index within `clause.literal_groups`.
        idx: Count,
        /// Quality score of the group.
        score: GroupScore,
    },
}

/// Up to two highest-scoring literal group indices for a clause (`MAX_LITERAL_GROUPS == 2`).
#[derive(Clone, Copy, Debug)]
pub(crate) enum TopLiteralGroups {
    /// No eligible literal groups survived filtering.
    None,
    /// Single highest-scoring group index.
    One(Count),
    /// Top two group indices in descending score order (stable on ties).
    Two {
        /// Highest-scoring group index.
        first: Count,
        /// Second-highest-scoring group index.
        second: Count,
    },
}

/// Accumulator emitting length-tiered SIMD Teddy chunks into a shared chunk and lane array.
pub(crate) struct TierChunkAcc {
    /// Compiled multi-needle SIMD Teddy chunks across all length tiers.
    pub(crate) chunks: Vec<LiteralChunk>,
    /// Dense per-`ScreenId` execution lane dispatch array.
    pub(crate) lanes: Vec<LiteralLane>,
    /// Running total of 8-needle sub-chunk states across emitted chunks.
    pub(crate) sub_chunk_total: Count,
}

/// Partitioned multi-needle chunk items split into eager-long, lazy-long, and short tiers.
pub(crate) struct TierPartition<'a> {
    /// Dense per-`ScreenId` execution lanes populated with byte-profile entries.
    pub(crate) lanes: Vec<LiteralLane>,
    /// Eager `>= 4`-byte literal chunk items.
    pub(crate) long_tier: Vec<ChunkItem<'a>>,
    /// Lazy or common-lowercase `>= 4`-byte literal chunk items.
    pub(crate) lazy_long_tier: Vec<ChunkItem<'a>>,
    /// Short `2..=3`-byte literal chunk items.
    pub(crate) short_tier: Vec<ChunkItem<'a>>,
}

/// Mutable compaction state remapping live literal needles to dense output `ScreenId`s.
pub(crate) struct CompactScreenState {
    /// Retained compacted literal needles.
    pub(crate) kept_needles: Vec<ByteBox>,
    /// Compacted needle IDs that belong to the lazy tier.
    pub(crate) kept_lazy: FxHashSet<ScreenId>,
    /// Per-raw-needle remap from old `ScreenId` to compacted `ScreenId`.
    pub(crate) remap: Vec<ScreenRemap>,
}

/// Inputs required to precompute base-admit bitsets and per-clause screening deltas.
pub(crate) struct AdmitTableInputs<'a> {
    /// Total number of rules in the compiled pack.
    pub(crate) rule_count: Count,
    /// All compiled clauses in ordinal order.
    pub(crate) clauses: &'a [CompiledClause],
    /// Live clause sets per dispatch trie node.
    pub(crate) node_live: &'a [ClauseSet],
    /// Emit clauses indexed by root syntax kind.
    pub(crate) emit_by_kind: &'a [Vec<ClauseId>],
    /// Exclude clauses indexed by root syntax kind.
    pub(crate) exclude_by_kind: &'a [Vec<ClauseId>],
    /// All active clauses indexed by root syntax kind.
    pub(crate) kind_clause_sets: &'a [ClauseSet],
    /// Clauses requiring root tokens indexed by root syntax kind.
    pub(crate) kind_token_sets: &'a [ClauseSet],
    /// Clauses reusing root tokens indexed by root syntax kind.
    pub(crate) kind_reuse_tok_sets: &'a [ClauseSet],
    /// Emit clauses dispatched through the indexed `binding_nodes` axis.
    pub(crate) binding_root_clauses: &'a [BindingRootClause],
}

/// Accumulated representative and member clause IDs for one file-guard equivalence group.
pub(crate) struct FileGuardGroupAcc {
    /// Representative clause whose file guards are evaluated once for the group.
    pub(crate) representative: ClauseId,
    /// All clauses sharing `representative`'s file guards.
    pub(crate) members: Vec<ClauseId>,
}

/// Compact 256-bit kind mask head paired with a flag raised when upper words are nonzero.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CompactMaskSplit {
    /// Low 256 kind bits (`0..256`).
    pub(crate) head: CompactKindWords,
    /// Raised when any kind bit at `>= 256` is set.
    pub(crate) hi_nonzero: Flag,
}

/// Mutable accumulators collected while partitioning clauses into base-admitted and screened sets.
pub(crate) struct ClausePartitionState {
    /// Bitset of unconditionally admitted emit clauses.
    pub(crate) base_admitted_bits: ClauseBitWords,
    /// Per-rule flag indicating an unconditionally admitted emit clause exists.
    pub(crate) base_rule_has_emit: Vec<Flag>,
    /// Union of descent masks across all base-admitted clauses.
    pub(crate) base_descend: DescendBits,
    /// Whether any base-admitted clause has an unknown descent mask.
    pub(crate) base_descend_unknown: Flag,
    /// Whether any base-admitted clause has a token root.
    pub(crate) base_has_token_roots: Flag,
    /// Whether any base-admitted clause requires token streams.
    pub(crate) base_needs_tokens: Flag,
    /// Whether any base-admitted clause requires control-flow analysis.
    pub(crate) base_needs_cfg: Flag,
    /// Whether any base-admitted clause requires ancestor tracking.
    pub(crate) base_needs_ancestors: Flag,
    /// Whether at least one unscreened emit clause exists.
    pub(crate) any_unscreened: Flag,
    /// Clause IDs evaluated dynamically during file screening.
    pub(crate) screened_clauses: Vec<ClauseId>,
    /// Deduplicated descent-mask list for screened clauses.
    pub(crate) descend_masks: Vec<DescendBits>,
    /// O(1) deduplication map from `DescendKey` to index in `descend_masks`.
    pub(crate) descend_index: FxHashMap<DescendKey, Count>,
    /// Metadata for screened emit clauses.
    pub(crate) emit_screened_meta: Vec<ScreenedClauseMeta>,
    /// Metadata for screened exclude clauses.
    pub(crate) exclude_screened_meta: Vec<ScreenedClauseMeta>,
    /// Flattened literal-group headers for screened clauses.
    pub(crate) flat_lit_clauses: Vec<FlatLitClause>,
    /// Flattened `(start, len)` spans into `flat_lit_ids`.
    pub(crate) flat_lit_groups: FlatLitSpans,
    /// Flattened literal screen IDs referenced by `flat_lit_groups`.
    pub(crate) flat_lit_ids: FlatScreenIds,
    /// Flattened regex-screen headers for screened clauses.
    pub(crate) flat_regex_clauses: Vec<FlatRegexClause>,
    /// Flattened regex screen IDs referenced by `flat_regex_clauses`.
    pub(crate) flat_regex_ids: FlatScreenIds,
    /// Compact node-kind tree-screen entries.
    pub(crate) node_tree_screens: Vec<CompactNodeScreen>,
    /// Compact token-kind tree-screen entries.
    pub(crate) token_tree_screens: Vec<CompactTokenScreen>,
    /// Representative clause ID and accumulated members per file-guard equivalence group.
    pub(crate) file_guard_groups: Vec<FileGuardGroupAcc>,
}

/// Precomputed base-admitted trie-live bitset and per-kind token/activity state.
pub(crate) struct BaseTrieAndKindState {
    /// Bitset of dispatch trie nodes active under unconditionally admitted clauses.
    pub(crate) trie_live: Vec<BitWord>,
    /// Per-kind activity and token-caching flags under base-admitted clauses.
    pub(crate) kind_flags: Vec<KindFlagBits>,
    /// Per-kind live token-root clause counts under base-admitted clauses.
    pub(crate) kind_tok_counts: Vec<KindTokCount>,
}

/// Packed per-clause bitmasks controlling semantic-summary screening and binding-root dispatch.
pub(crate) struct SemanticAdmitMasks {
    /// Emit clauses having a non-empty `required_semantic` summary mask.
    pub(crate) semantic_screen: WordBitset,
    /// Emit clauses dispatched through `binding_root_clauses`.
    pub(crate) binding_root: WordBitset,
    /// Emit clauses requiring a preorder AST traversal.
    pub(crate) ast_clauses: WordBitset,
}

/// Pre-loop clause-level bitmasks and binding-root membership collected before partitioning.
pub(crate) struct InitialClauseMasks {
    /// Per-clause flag raised for binding-root emit clauses.
    pub(crate) is_binding_root: Vec<Flag>,
    /// Bitset of binding-root emit clauses.
    pub(crate) binding_root_bits: ClauseBitWords,
    /// Bitset of emit clauses having a non-empty `required_semantic` summary mask.
    pub(crate) semantic_screen_bits: ClauseBitWords,
    /// Bitset of emit clauses requiring a preorder AST traversal.
    pub(crate) ast_clause_bits: ClauseBitWords,
}

/// Precomputed delta buffers emitted when dynamically admitting screened clauses.
pub(crate) struct DeltaBuffers {
    /// Concatenated word-packed trie masks activated by screened clauses.
    pub(crate) delta_trie_words: Vec<TrieWordMask>,
    /// Concatenated root syntax kinds activated by screened clauses.
    pub(crate) delta_kinds: DeltaKindCodes,
    /// Per-clause delta headers for screened emit clauses.
    pub(crate) screened_deltas: Vec<ScreenedClauseDelta>,
    /// Per-clause delta headers for screened exclude clauses.
    pub(crate) exclude_deltas: Vec<ScreenedClauseDelta>,
}

/// Bitset and dense `cid -> slot` lookup index for bitset-driven post-parse scans.
pub(crate) struct ClauseSlotIndex {
    /// Presence bitset matching `admitted_bits` words.
    pub(crate) bits: WordBitset,
    /// Dense `cid -> slot` map (`u16::MAX` if absent).
    pub(crate) slots: SlotMapU16,
}

/// Classification of each clause for reverse-incidence trie delta collection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ClauseScreenClass {
    /// Unconditionally admitted base clause (no dynamic delta needed).
    BaseAdmitted,
    /// Screened emit clause needing deltas only for non-base-live trie nodes.
    ScreenedEmit,
    /// Screened exclude clause needing deltas for all live trie nodes.
    ScreenedExclude,
}

/// Result of attempting to intern a moved ancestor target shape into `ScopedGuardCatalog`.
pub(crate) enum InternGuardOutcome {
    /// Guard catalog reached the 64-guard cap or target had empty trigger kinds; returns the shape.
    Full(CompiledShape),
    /// Guard was interned at bit position `gid`; returns the compiled target shape.
    Assigned {
        /// Bit ordinal (`0..64`).
        gid: ScopedGuardBit,
        /// Raised when evaluating the guard clause requires active ancestor frames.
        needs_ancestors: Flag,
        /// Target shape after guard compilation.
        target: CompiledShape,
    },
}

/// Updated clause root shape paired with its hoisted scoped-guard outcome.
pub(crate) struct HoistedShape {
    /// Clause root shape with eligible closed ancestor edges detached.
    pub(crate) root: CompiledShape,
    /// Hoisted guard bitmasks, ancestor demand flag, and detached positive targets.
    pub(crate) outcome: HoistOutcome,
}

/// Result of hoisting closed ancestor guards out of a single clause's `CompiledShape`.
pub(crate) struct HoistOutcome {
    /// Positive (`req`) and negative (`forbid`) scoped-guard bitmasks for the clause.
    pub(crate) guards: ClauseScopedGuards,
    /// Raised when any hoisted guard requires `WalkPassReader` to maintain `ancestors`.
    pub(crate) needs_ancestors: Flag,
    /// Detached positive guard targets whose required syntax kinds must still feed tree screening.
    pub(crate) hoisted_positive_targets: Vec<CompiledShape>,
}

/// Finalized pack-wide scoped ancestor guards paired with per-kind trigger bitmasks.
pub(crate) struct FinishedScopedGuards {
    /// Compiled scoped ancestor guards indexed by dense bit position (`0..64`).
    pub(crate) guards: Box<[ScopedAncestorGuard]>,
    /// Per-syntax-kind bitmask of guards triggered when entering a node of that kind.
    pub(crate) kind_masks: ScopedGuardKindMasks,
}

/// Immediate-parent and grandparent `KindMask` prefilters extracted from direct `Parent` edges.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ParentPrefilters {
    /// Required immediate-parent kind mask when `has_parent_mask` is raised.
    pub(crate) parent_mask: KindMask,
    /// Raised when `parent_mask` restricts the immediate parent kind.
    pub(crate) has_parent_mask: Flag,
    /// Required grandparent kind mask when `has_grandparent_mask` is raised.
    pub(crate) grandparent_mask: KindMask,
    /// Raised when `grandparent_mask` restricts the grandparent kind.
    pub(crate) has_grandparent_mask: Flag,
}

/// Direct `Parent` edge lookup result during guard prefilter extraction.
pub(crate) enum DirectParentEdge<'a> {
    /// No direct positive `Parent` edge with explicit target kinds exists.
    Absent,
    /// Matching direct positive `Parent` edge.
    Found(&'a CompiledEdge),
}

/// Worklist step for the single-pass read-only closed-ancestor candidate scan.
pub(crate) enum GuardScanStep<'a> {
    /// Queue positive direct children and ancestor edge scan for `shape`.
    Shape {
        /// Shape currently visited along the positive direct child chain.
        shape: &'a CompiledShape,
        /// Current chain depth below the clause root (`0..=MAX_HOIST_CHAIN_DEPTH`).
        depth: Count,
        /// Union of syntax kinds along intermediate shapes from the clause root to `shape`.
        chain_mask: KindMask,
    },
    /// Inspect remaining edges of a shape for candidate `Ancestor` guards.
    ScanAncestors {
        /// Remaining edges on the current shape.
        edges: &'a [CompiledEdge],
        /// Union of syntax kinds along intermediate shapes from the clause root to this shape.
        chain_mask: KindMask,
    },
    /// Verify remaining edges inside candidate `cand_idx`'s target shape are closed.
    CheckGuardEdges {
        /// Candidate ordinal in `closed_candidates`.
        cand_idx: Count,
        /// Remaining edges to validate inside the candidate target subtree.
        edges: &'a [CompiledEdge],
    },
}

/// Worklist frame for iterative closed-ancestor guard hoisting across positive direct child chains.
pub(crate) struct HoistFrame<'a> {
    /// Mutable shape currently being inspected for hoistable `Ancestor` edges.
    pub(crate) shape: &'a mut CompiledShape,
    /// Current chain depth below the clause root (`0..=MAX_HOIST_CHAIN_DEPTH`).
    pub(crate) depth: Count,
    /// Union of syntax kinds along intermediate shapes from the clause root to `shape`.
    pub(crate) chain_mask: KindMask,
}

/// Reusable state threaded through iterative closed-ancestor guard hoisting.
pub(crate) struct GuardHoistState<'a> {
    /// Pack-wide scoped ancestor guard catalog.
    pub(crate) catalog: &'a mut ScopedGuardCatalog,
    /// Language node-kind mask passed to VM compilation.
    pub(crate) node_kinds: KindMask,
    /// Precomputed closed-guard verdicts indexed by DFS candidate encounter order.
    pub(crate) closed_candidates: Vec<Flag>,
    /// Next candidate ordinal consumed from `closed_candidates`.
    pub(crate) next_cand: Count,
    /// Accumulated guard bitmasks and detached positive targets for the clause.
    pub(crate) out: HoistOutcome,
    /// Reusable sorted-unique trigger kind set avoiding per-guard sorting allocations.
    pub(crate) trigger_set: BTreeSet<KindBits>,
    /// Reusable canonical deduplication key scratch buffer.
    pub(crate) key_buf: CompilerString,
    /// Reusable edge retention buffer drained per visited shape.
    pub(crate) kept_edges: Vec<CompiledEdge>,
}
