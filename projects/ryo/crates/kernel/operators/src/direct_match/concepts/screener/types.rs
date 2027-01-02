//! Passive data types and reusable per-worker screening scratch.

use crate::direct_match::concepts::screen_ir::schema::{LiteralChunk, LiteralLane};
use crate::direct_match::concepts::vm_ir::schema::{
    BitWord, ClauseId, DescendBits, KindFlagBits, KindTokCount, TrieId,
};
use crate::direct_match::schema::RuleOrdinal;
use ryo_language::walk::concepts::syntax_tree::schema::{
    FileSemanticSummary, KindMask, TokenSelection,
};
use ryo_language::{ByteSpan, Flag};

/// Active phase cached in worker prepared tables (`trie_live`, `kind_flags`, `effective_kind_trie`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TablePhase {
    /// Cache is empty or invalidated.
    Invalid,
    /// Cache holds Phase-1 emit tables.
    Emit,
    /// Cache holds Phase-2 exclude tables.
    Exclude,
}

/// Transparent byte offset inside a screened file buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(transparent)]
pub(super) struct ScreenByteOffset(pub(super) usize);

/// Transparent index into a 64-bit word bitset slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct WordIndex(pub(super) usize);

/// Transparent raw 64-bit bitset mask word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct RawBitMask(pub(super) u64);

/// Transparent 128-bit `BaseAdmitState::program_id` cache tag (`[0, 0]` = invalid).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct ProgramCacheId(pub(super) [u64; 2]);

/// Transparent literal screen pattern index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct LiteralScreenIndex(pub(super) usize);

/// Transparent index into `BaseAdmitState::flat_lit_ids`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct LitIdIndex(pub(super) usize);

/// Transparent index into `BaseAdmitState::flat_regex_ids`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct RegexIdIndex(pub(super) usize);

/// Inclusive-exclusive slice range into `BaseAdmitState::flat_lit_ids`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct LitIdRange {
    /// Inclusive start index inside `flat_lit_ids`.
    pub(super) start: LitIdIndex,
    /// Exclusive end index inside `flat_lit_ids`.
    pub(super) end: LitIdIndex,
}

/// Inclusive-exclusive slice range into `BaseAdmitState::flat_regex_ids`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RegexIdRange {
    /// Inclusive start index inside `flat_regex_ids`.
    pub(super) start: RegexIdIndex,
    /// Exclusive end index inside `flat_regex_ids`.
    pub(super) end: RegexIdIndex,
}

/// Transparent literal chunk index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct ChunkIndex(pub(super) usize);

/// Transparent needle index inside one literal chunk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct LocalNeedleIndex(pub(super) usize);

/// Transparent rule count for Phase-1 hit buffer resets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct ScreenRuleCount(pub(super) usize);

/// Lexical token-root selection scope (`TokenSelection::All` vs masked).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TokenScopeMode {
    /// Select only tokens matching the accumulated kind mask.
    OnlyMasked,
    /// Select every token kind in the file.
    AllTokens,
}

/// Transparent count of leading `DescendBits` words to bitwise-OR.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct DescendWordCount(pub(super) usize);

/// Scan state for a lazy single-level SIMD Teddy literal chunk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LitChunkState {
    /// Chunk has not yet been scanned against the current file.
    Unscanned,
    /// Chunk-level Teddy proved zero patterns in this chunk occur in the file.
    AllAbsent,
    /// Earliest leftmost match start offset observed in this chunk.
    HitAt(ScreenByteOffset),
}

/// Cached evaluation verdict for a lazy per-file regex screen entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    /// Entry has not yet been evaluated for the current file.
    Pending,
    /// Entry matched the current file.
    Matched,
    /// Entry did not match the current file.
    Missed,
}

/// Cached whole-file byte-guard scan outcome (`!src.is_ascii()` or rare-control scan).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ByteGuardState {
    /// Guard has not been scanned yet for the current file.
    Unchecked,
    /// No matching byte exists in the current file.
    Absent,
    /// At least one matching byte exists in the current file.
    Present,
}

/// Token-root scan plan computed per file after parsing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TokenRootPlan {
    /// Whether any AST-owned token-root clause may match tokens during the preorder walk.
    pub check_tokens: Flag,
    /// Lexical token selection required across AST-owned token-root clauses.
    pub selection: TokenSelection,
    /// Union of allowed direct owner AST kinds across active AST-owned token-root clauses.
    pub owner_kind_mask: KindMask,
    /// Raised when at least one active AST-owned token-root clause permits any owner kind.
    pub all_owners_eligible: Flag,
    /// Raised when at least one active AST-owned token-root clause checks ancestor kind masks.
    pub needs_anc_mask: Flag,
    /// Whether any context-free flat token-root clause is active for this file.
    pub has_flat_tokens: Flag,
    /// Lexical token selection required across context-free flat token-root clauses.
    pub flat_selection: TokenSelection,
}

/// Lexical-only scan plan computed for rejected files exposing `LexicalFileServicePort`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LexicalRootPlan {
    /// Whether any context-free flat token-root clause is active for this rejected file.
    pub has_flat_tokens: Flag,
    /// Lexical token selection required across active flat token-root clauses.
    pub flat_selection: TokenSelection,
    /// Whether any fact-tested syntax-independent token-root clause is active for this rejected file.
    pub has_direct_tokens: Flag,
    /// Lexical token selection required across active direct lexical token-root clauses.
    pub direct_selection: TokenSelection,
}

/// Phase-2 exclude walk activation status and token-root scan plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExcludePlan {
    /// No exclude clauses are admitted for any rule that produced an emit hit.
    Inactive,
    /// At least one exclude clause is active and requires a targeted Phase-2 walk.
    Active(Box<TokenRootPlan>),
}

/// Paired owning rule ordinal and source byte span for one Phase-1 finding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RuleHitSpan {
    /// Zero-based rule index that produced the Phase-1 hit.
    pub rule: RuleOrdinal,
    /// Source byte span of the Phase-1 hit.
    pub span: ByteSpan,
}

/// Zero-copy borrowed view of active per-file screening tables.
#[derive(Clone, Copy, Debug)]
pub struct ActiveScreenView<'a> {
    /// Canonical per-clause admission bitset (64 clauses per word).
    pub admitted_bits: &'a [BitWord],
    /// Admitted direct lexical token-root clauses (populated strictly on rejected-file lexical passes).
    pub active_token_roots: &'a [ClauseId],
    /// Sorted byte spans of Phase-1 hits eligible for Phase-2 subtree span pruning.
    pub exclude_hit_spans: &'a [ByteSpan],
    /// Whether Phase-2 exclude walk may skip subtrees disjoint from `exclude_hit_spans`.
    pub has_exclude_hit_spans: Flag,
    /// Sorted Phase-1 `(rule, span)` hits for per-clause `exclude_in_root` dispatch pruning.
    pub exclude_rule_hits: &'a [RuleHitSpan],
    /// Whether `exclude_rule_hits` holds exact Phase-1 spans for per-clause exclude pruning.
    pub has_exclude_rule_hits: Flag,
    /// Per-kind bitmask (`KF_DESCEND | KF_ACTIVE | KF_CACHE_TOKS`).
    pub kind_flags: &'a [KindFlagBits],
    /// Per-kind collapsed effective root `TrieId` after skipping dead leading splits.
    pub effective_kind_trie: &'a [TrieId],
    /// Packed per-`TrieNode` liveness bitset for the current file (64 nodes per word).
    pub trie_live: &'a [BitWord],
    /// File-level semantic summary observed during `prepare_tables` (or `Unsupported`).
    pub last_semantic_summary: FileSemanticSummary,
    /// Raised when at least one clause remains admitted after post-parse kind and semantic pruning.
    pub has_any_active_clauses: Flag,
}

/// Borrowed slices of `LiteralScreen::Automaton` for lazy per-group evaluation.
pub(super) struct LiteralTables<'a> {
    /// Single-level multi-needle SIMD Teddy chunks scanned lazily at most once per file.
    pub(super) chunks: &'a [LiteralChunk],
    /// Dense per-`ScreenId` execution lane dispatch table (`Byte`, `NonAscii`, or `Chunk`).
    pub(super) lanes: &'a [LiteralLane],
}

/// Outcome of filtering Phase-2 exclude clauses for one file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ExcludeActivation {
    /// Raised when at least one exclude clause survived filtering.
    pub(super) any: Flag,
    /// Raised when every surviving exclude clause has `exclude_in_root` set.
    pub(super) all_exclude_in_root: Flag,
}

/// Snapshot of syntax-tree node and token kind presence masks for unified post-parse clause filtering.
#[derive(Clone, Copy, Debug)]
pub(super) struct TreeKindMasks {
    /// Raised when the syntax tree supports absent-node kind masks.
    pub(super) check_nodes: Flag,
    /// Mask of syntax node kinds absent from the parsed tree.
    pub(super) absent_nodes: KindMask,
    /// Raised when token kind filtering is enabled for this pass.
    pub(super) check_tokens: Flag,
    /// Raised when the syntax tree provides bulk token kind masks.
    pub(super) has_token_mask: Flag,
    /// Mask of token kinds present in the parsed tree.
    pub(super) present_tokens: KindMask,
    /// Mask of token kinds with adjacent duplicates in the parsed tree.
    pub(super) adjacent_tokens: KindMask,
}

/// Outcome of matching one token-root clause's required token kinds against a file's masks.
#[derive(Clone, Copy, Debug)]
pub(super) enum TokenRootKindMatch {
    /// None of the clause's required token kinds appear in the file.
    Absent,
    /// At least one required token kind appears (or the clause matches any token kind).
    Matched(KindMask),
}

/// Borrowed per-file table preparation context pairing worker scratch with one syntax tree.
pub(super) struct TablePrepareCtx<'a, T> {
    /// Reusable per-worker screening scratch buffers.
    pub(super) scratch: &'a mut ScreenWorkerScratch,
    /// Borrowed live syntax tree for kind-mask, semantic-summary, and token-stream queries.
    pub(super) tree: &'a T,
}

/// Reusable per-worker screening scratch buffers (zero per-file heap churn).
#[derive(Debug)]
pub(super) struct ScreenWorkerScratch {
    /// Canonical bitset of admitted clauses for the active phase (64 clauses per word).
    pub(super) admitted_bits: Vec<BitWord>,
    /// Pre-parse admitted exclude clause bitset preserved across Phase 1 for Phase-2 activation.
    pub(super) exclude_admitted_bits: Vec<BitWord>,
    /// Bitset of literal screen patterns present in the current file.
    pub(super) present_bits: Vec<BitWord>,
    /// Bitset of literal screen patterns already resolved (present or absent) in the current file.
    pub(super) checked_bits: Vec<BitWord>,
    /// Per-chunk single-level SIMD Teddy state for lazy literal multi-needle screening.
    pub(super) lit_chunk_state: Vec<LitChunkState>,
    /// Lazy evaluation cache for regex screen entries.
    pub(super) regex_cache: Vec<Verdict>,
    /// Lazy cached non-ASCII (`>= 0x80`) byte presence for the current file.
    pub(super) non_ascii_state: ByteGuardState,
    /// Lazy cached non-printable-control or non-ASCII byte presence for the current file.
    pub(super) non_printable_state: ByteGuardState,
    /// Lazy cached backslash (`\`) byte presence for `RegexByteGuard::OrBackslashOrNonAscii`.
    pub(super) backslash_state: ByteGuardState,
    /// Union of syntax kinds that require subtree descent in the current file.
    pub(super) file_descend: DescendBits,
    /// Raised when an active clause requires descending into unknown kinds.
    pub(super) descend_unknown: Flag,
    /// Raised when any admitted clause uses a token root.
    pub(super) has_token_roots: Flag,
    /// Raised when any admitted clause requires parser token capture.
    pub(super) needs_tokens: Flag,
    /// Raised when any admitted clause requires control-flow graph construction.
    pub(super) needs_cfg: Flag,
    /// Raised when any admitted clause requires ancestor stacks during the walk.
    pub(super) file_needs_ancestors: Flag,
    /// Raised when at least one clause survived file-level path, glob, or flag guards.
    pub(super) file_guards_matched: Flag,
    /// Admitted direct lexical token-root clauses (populated strictly on rejected-file lexical passes).
    pub(super) active_token_roots: Vec<ClauseId>,
    /// Sorted Phase-1 hit byte spans used to prune Phase-2 exclude subtrees.
    pub(super) exclude_hit_spans: Vec<ByteSpan>,
    /// Sorted Phase-1 `(rule, span)` hits for per-clause exclude dispatch pruning.
    pub(super) exclude_rule_hits: Vec<RuleHitSpan>,
    /// Raised when Phase-1 hit spans are exact for Phase-2 exclude pruning.
    pub(super) exclude_spans_exact: Flag,
    /// Raised when `exclude_hit_spans` may be used for subtree pruning.
    pub(super) has_exclude_hit_spans: Flag,
    /// Raised when `exclude_rule_hits` may be used for per-clause exclude pruning.
    pub(super) has_exclude_rule_hits: Flag,
    /// Per-kind bitmask table (`KF_DESCEND | KF_ACTIVE | KF_CACHE_TOKS`).
    pub(super) kind_flags: Vec<KindFlagBits>,
    /// Per-kind collapsed effective root `TrieId` table for the active pass.
    pub(super) effective_kind_trie: Vec<TrieId>,
    /// Per-kind token-root clause count scratch for `KF_CACHE_TOKS` computation.
    pub(super) kind_tok_scratch: Vec<KindTokCount>,
    /// Packed per-`TrieNode` liveness bitset for the current file.
    pub(super) trie_live: Vec<BitWord>,
    /// Cached `BaseAdmitState::program_id` currently materialized in prepared tables (`0` = invalid).
    pub(super) cached_program_id: ProgramCacheId,
    /// Cached pass phase (`Emit` vs `Exclude`) currently materialized in prepared tables.
    pub(super) cached_phase: TablePhase,
    /// Cached exact `admitted_bits` key for prepared-table reuse across files.
    pub(super) cached_admitted_bits: Vec<BitWord>,
    /// Cached `file_descend` corresponding to `cached_admitted_bits`.
    pub(super) cached_file_descend: DescendBits,
    /// Cached `descend_unknown` corresponding to `cached_admitted_bits`.
    pub(super) cached_descend_unknown: Flag,
    /// Cached `has_token_roots` corresponding to `cached_admitted_bits`.
    pub(super) cached_has_token_roots: Flag,
    /// Cached `file_needs_ancestors` corresponding to `cached_admitted_bits`.
    pub(super) cached_needs_ancestors: Flag,
    /// Per-rule flags marking whether at least one emit clause was admitted (only used with excludes).
    pub(super) rule_has_emit: Vec<Flag>,
    /// Per-rule flags marking whether Phase-1 produced at least one hit.
    pub(super) hit_rules: Vec<Flag>,
    /// File-level semantic summary queried lazily during `prepare_tables`.
    pub(super) last_semantic_summary: FileSemanticSummary,
    /// Raised when at least one clause remains admitted after post-parse kind and semantic pruning.
    pub(super) has_any_active_clauses: Flag,
}

/// Step verdict while collapsing leading dead splits in a root dispatch trie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RootCollapseStep {
    /// Current node has at least one live constrained branch or is a leaf; stop collapsing.
    Stop,
    /// All constrained branches of the current node are dead; advance to the given wildcard/next node.
    Advance(TrieId),
}

/// Reusable per-worker screening scratch owned outside stateless `ScreenerServicePort`.
#[derive(Debug)]
pub struct ScreenScratch(pub(super) ScreenWorkerScratch);
