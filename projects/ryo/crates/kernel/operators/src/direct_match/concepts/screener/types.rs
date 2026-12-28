//! Passive data types and reusable per-worker screening scratch.

use crate::direct_match::concepts::vm_ir::schema::TrieId;
use crate::direct_match::schema::{
    BitWord, ClauseId, DescendBits, KindFlagBits, KindTokCount, RuleOrdinal,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    FileSemanticSummary, KindMask, SyntaxToken, TokenSelection,
};
use ryo_language::{ByteSpan, Count, Flag};

/// Scan state for a lazy 2-level SIMD Teddy literal chunk or 8-needle sub-chunk.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LitChunkState {
    /// Chunk has not yet been scanned against the current file.
    Unscanned,
    /// Chunk-level Teddy proved zero patterns in this chunk occur in the file.
    AllAbsent,
    /// Earliest leftmost match start offset observed in this chunk (`resume_at` for sub-chunk / finder checks).
    HitAt(usize),
}

/// Scan state for a lazy case-insensitive literal chunk.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ChunkScanState {
    /// Chunk has not yet been scanned against the current file.
    Unscanned,
    /// Chunk has already been scanned against the current file.
    Scanned,
}

/// Per-clause eligibility state during AST-owned token-root prechecking.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PrecheckState {
    /// Clause is not scheduled for AST-owned token-root prechecking.
    Inactive,
    /// Clause is active in AST-owned token-root prechecking.
    Active,
}

/// Cached evaluation verdict for a lazy per-file literal finder or regex screen entry.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Verdict {
    /// Entry has not yet been evaluated for the current file.
    Pending,
    /// Entry matched the current file.
    Matched,
    /// Entry did not match the current file.
    Missed,
}

/// Cached non-ASCII (`>= 0x80`) byte presence resolved lazily via 8-byte SWAR.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum NonAsciiState {
    /// Non-ASCII presence has not been checked yet for this file.
    Unchecked,
    /// At least one byte `>= 0x80` exists in this file.
    Present,
    /// File is pure 7-bit ASCII (`0x00..=0x7F`).
    Absent,
}

/// Lazy SIMD/SWAR per-file byte-presence and line-length cache.
///
/// Dispatches each byte predicate directly to its 20–25 GB/s SIMD (`memchr`/`memchr2`/`memchr3`)
/// or carry-free 8-byte SWAR primitive and caches resolved verdicts across all screens in one file.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct FileByteProfile {
    /// Bitmask of ASCII bytes (`0..128`) already resolved via SIMD `memchr`.
    pub(super) ascii_checked: u128,
    /// Bitmask of resolved ASCII bytes (`0..128`) confirmed present in `src`.
    pub(super) ascii_present: u128,
    /// Cached presence of any non-ASCII byte (`>= 0x80`).
    pub(super) non_ascii: NonAsciiState,
    /// Raised once rare ASCII control bytes and `present_high` have been scanned via SWAR.
    pub(super) ctrl_high_scanned: Flag,
    /// Bitmask of observed rare ASCII control bytes (`0..32` excluding `\t`/`\n`/`\r`).
    pub(super) rare_ctrl_mask: u32,
    /// Bitmask of observed high bytes (`128..256`, shifted by `-128`).
    pub(super) present_high: u128,
    /// Byte offset up to which `MinLineLen` `memchr_iter(b'\n')` has scanned.
    pub(super) line_len_cursor: usize,
    /// Maximum single-line byte length observed within `0..line_len_cursor`.
    pub(super) max_line_len: usize,
    /// Raised once `MinLineLen` scanning has reached EOF.
    pub(super) line_len_exhausted: Flag,
    /// Highest byte offset inspected on this file by byte-profile scans.
    pub(super) scanned_up_to: usize,
}

impl FileByteProfile {
    /// Construct an empty unscanned byte profile.
    #[inline]
    pub(super) const fn empty() -> Self {
        Self {
            ascii_checked: 0,
            ascii_present: 0,
            non_ascii: NonAsciiState::Unchecked,
            ctrl_high_scanned: Flag::Lowered,
            rare_ctrl_mask: 0,
            present_high: 0,
            line_len_cursor: 0,
            max_line_len: 0,
            line_len_exhausted: Flag::Lowered,
            scanned_up_to: 0,
        }
    }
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

/// Zero-copy borrowed view of active per-file screening tables.
#[derive(Clone, Copy, Debug)]
pub struct ActiveScreenView<'a> {
    /// Per-clause admission flags.
    pub admitted: &'a [Flag],
    /// Bitset mirror of admitted clauses.
    pub admitted_bits: &'a [BitWord],
    /// Admitted AST-owned token-root clauses active for this file.
    pub active_token_roots: &'a [ClauseId],
    /// Admitted context-free flat token-root clauses active for this file.
    pub active_flat_token_roots: &'a [ClauseId],
    /// Sorted byte spans of candidate AST-owned root tokens when exact span pruning is active.
    pub active_tok_spans: &'a [ByteSpan],
    /// Whether `active_tok_spans` covers every active AST-owned token-root clause in this file.
    pub has_exact_tok_spans: Flag,
    /// Sorted byte spans of Phase-1 hits eligible for Phase-2 subtree span pruning.
    pub exclude_hit_spans: &'a [ByteSpan],
    /// Whether Phase-2 exclude walk may skip subtrees disjoint from `exclude_hit_spans`.
    pub has_exclude_hit_spans: Flag,
    /// Sorted `(rule, span)` Phase-1 hits for per-clause `exclude_in_root` dispatch pruning.
    pub exclude_rule_hits: &'a [(RuleOrdinal, ByteSpan)],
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

/// Flat range inside `ScreenWorkerScratch::precheck_live_chunks` for one token kind bucket.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct PrecheckChunkRange {
    /// Raised once this token kind's live regex chunks have been computed for the current file.
    pub(super) scanned: Flag,
    /// Raised when at least one active precheck clause is indexed in `bucket.exact_line`.
    pub(super) has_active_line_exact: Flag,
    /// Inclusive start index inside `precheck_live_chunks`.
    pub(super) start: u32,
    /// Number of live chunk indices belonging to this token kind.
    pub(super) len: u16,
}

impl PrecheckChunkRange {
    /// Construct an unscanned empty chunk range.
    pub(super) const fn unscanned() -> Self {
        Self {
            scanned: Flag::Lowered,
            has_active_line_exact: Flag::Lowered,
            start: 0,
            len: 0,
        }
    }
}

/// Per-bucket `O(R + T)` precheck summary for clauses indexed solely by owning AST kind.
#[derive(Clone, Copy)]
pub(super) struct OwnerBucketPrecheck {
    /// Raised once `bucket.owner_kind` has been summarized for this bucket.
    pub(super) initialized: Flag,
    /// Raised when at least one active owner-kind clause needs neither line-head nor adjacent-same-kind.
    pub(super) has_any: Flag,
    /// Largest `max_end` (`u32::MAX` if unbounded) among active plain owner-kind clauses.
    pub(super) max_any_end: u32,
    /// Raised when at least one active owner-kind clause requires line-head (and not adjacent-same-kind).
    pub(super) has_line_head: Flag,
    /// Largest `max_end` (`u32::MAX` if unbounded) among active line-head owner-kind clauses.
    pub(super) max_line_head_end: u32,
    /// Raised when at least one active owner-kind clause requires adjacent-same-kind (and not line-head).
    pub(super) has_adj: Flag,
    /// Largest `max_end` (`u32::MAX` if unbounded) among active adjacent-same-kind owner-kind clauses.
    pub(super) max_adj_end: u32,
    /// Raised when at least one active owner-kind clause requires both line-head and adjacent-same-kind.
    pub(super) has_adj_line_head: Flag,
    /// Largest `max_end` (`u32::MAX` if unbounded) among active adjacent+line-head owner-kind clauses.
    pub(super) max_adj_line_head_end: u32,
    /// Raised once at least one token in this bucket was observed.
    pub(super) seen_any: Flag,
    /// Smallest `tok.span.end.0` observed among tokens in this bucket.
    pub(super) min_any_end: u32,
    /// Raised once at least one line-head token in this bucket was observed.
    pub(super) seen_line_head: Flag,
    /// Smallest `tok.span.end.0` observed among line-head tokens in this bucket.
    pub(super) min_line_head_end: u32,
    /// Raised once at least one adjacent-same-kind token in this bucket was observed.
    pub(super) seen_adj: Flag,
    /// Smallest `tok.span.end.0` observed among adjacent-same-kind tokens in this bucket.
    pub(super) min_adj_end: u32,
    /// Raised once at least one adjacent-same-kind line-head token in this bucket was observed.
    pub(super) seen_adj_line_head: Flag,
    /// Smallest `tok.span.end.0` observed among adjacent-same-kind line-head tokens in this bucket.
    pub(super) min_adj_line_head_end: u32,
}

impl OwnerBucketPrecheck {
    /// Construct an uninitialized empty owner-bucket precheck state.
    pub(super) const fn empty() -> Self {
        Self {
            initialized: Flag::Lowered,
            has_any: Flag::Lowered,
            max_any_end: 0,
            has_line_head: Flag::Lowered,
            max_line_head_end: 0,
            has_adj: Flag::Lowered,
            max_adj_end: 0,
            has_adj_line_head: Flag::Lowered,
            max_adj_line_head_end: 0,
            seen_any: Flag::Lowered,
            min_any_end: u32::MAX,
            seen_line_head: Flag::Lowered,
            min_line_head_end: u32::MAX,
            seen_adj: Flag::Lowered,
            min_adj_end: u32::MAX,
            seen_adj_line_head: Flag::Lowered,
            min_adj_line_head_end: u32::MAX,
        }
    }
}

/// Reusable per-worker screening scratch buffers (zero per-file heap churn).
pub(super) struct ScreenWorkerScratch {
    /// Per-clause admission flags for the current file.
    pub(super) admitted: Vec<Flag>,
    /// Bitset mirror of admitted clauses for the current file.
    pub(super) admitted_bits: Vec<BitWord>,
    /// Bitset of literal screen patterns present in the current file.
    pub(super) present_bits: Vec<BitWord>,
    /// Bitset of literal screen patterns already resolved (present or absent) in the current file.
    pub(super) checked_bits: Vec<BitWord>,
    /// Per-chunk 2-level SIMD Teddy state for lazy literal multi-needle screening.
    pub(super) lit_chunk_state: Vec<LitChunkState>,
    /// Per-8-needle sub-chunk SIMD Teddy state for hit literal chunks.
    pub(super) lit_sub_state: Vec<LitChunkState>,
    /// Bitset of case-insensitive screen words present in the current file.
    pub(super) ci_present_bits: Vec<BitWord>,
    /// Per-chunk scan completion state for case-insensitive screening.
    pub(super) ci_chunk_scanned: Vec<ChunkScanState>,
    /// Lazy evaluation cache for regex screen entries.
    pub(super) regex_cache: Vec<Verdict>,
    /// Unified lazy chunked 8-byte SWAR byte-presence and line-length profile for the current file.
    pub(super) byte_profile: FileByteProfile,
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
    /// Admitted AST-owned token-root clauses for the current file.
    pub(super) active_token_roots: Vec<ClauseId>,
    /// Admitted context-free flat token-root clauses for the current file.
    pub(super) active_flat_token_roots: Vec<ClauseId>,
    /// Sorted candidate root-token byte spans for exact subtree pruning.
    pub(super) active_tok_spans: Vec<ByteSpan>,
    /// Raised when `active_tok_spans` covers all active AST-owned token-root clauses.
    pub(super) has_exact_tok_spans: Flag,
    /// Sorted Phase-1 hit byte spans used to prune Phase-2 exclude subtrees.
    pub(super) exclude_hit_spans: Vec<ByteSpan>,
    /// Sorted `(rule, span)` Phase-1 hits for per-clause exclude dispatch pruning.
    pub(super) exclude_rule_hits: Vec<(RuleOrdinal, ByteSpan)>,
    /// Raised when Phase-1 hit spans are exact for Phase-2 exclude pruning.
    pub(super) exclude_spans_exact: Flag,
    /// Raised when `exclude_hit_spans` may be used for subtree pruning.
    pub(super) has_exclude_hit_spans: Flag,
    /// Raised when `exclude_rule_hits` may be used for per-clause exclude pruning.
    pub(super) has_exclude_rule_hits: Flag,
    /// Reusable token buffer for AST-owned token-root prechecking.
    pub(super) tok_precheck: Vec<SyntaxToken>,
    /// Per-clause survival flags during indexed AST-owned token prechecking.
    pub(super) tok_clause_survived: Vec<Flag>,
    /// Per-clause eligibility state for prechecked AST-owned token roots.
    pub(super) tok_clause_precheck: Vec<PrecheckState>,
    /// Reusable flat pool of live regex chunk indices for token-root prechecking.
    pub(super) precheck_live_chunks: Vec<usize>,
    /// Reusable per-token-kind lazy range table into `precheck_live_chunks`.
    pub(super) precheck_kind_range: Vec<PrecheckChunkRange>,
    /// Reusable dirty list of token kinds whose `precheck_kind_range` was populated this file.
    pub(super) precheck_touched_chunks: Vec<usize>,
    /// Reusable per-token-kind `O(R + T)` owner-kind precheck summaries.
    pub(super) precheck_owner_by_kind: Vec<OwnerBucketPrecheck>,
    /// Reusable dirty list of token kinds whose `precheck_owner_by_kind` was populated this file.
    pub(super) precheck_touched_owners: Vec<usize>,
    /// Reusable live regex chunk indices for `node_any_token_dispatch`.
    pub(super) precheck_live_any_chunks: Vec<usize>,
    /// Reusable lazy file line-start offsets during token-root prechecking.
    pub(super) precheck_line_starts: Vec<Count>,
    /// Per-kind bitmask table (`KF_DESCEND | KF_ACTIVE | KF_CACHE_TOKS`).
    pub(super) kind_flags: Vec<KindFlagBits>,
    /// Per-kind collapsed effective root `TrieId` table for the active pass.
    pub(super) effective_kind_trie: Vec<TrieId>,
    /// Per-kind token-root clause count scratch for `KF_CACHE_TOKS` computation.
    pub(super) kind_tok_scratch: Vec<KindTokCount>,
    /// Packed per-`TrieNode` liveness bitset for the current file.
    pub(super) trie_live: Vec<BitWord>,
    /// Non-zero `BaseAdmitState::program_id` currently cached in `trie_live`/`kind_flags`/`effective_kind_trie` (`0` = invalid).
    pub(super) cached_tables_program: u64,
    /// Cached masked screened-delta words (`admitted_bits[w] & screened_delta_bits[w]`) for table reuse.
    pub(super) cached_delta_words: Vec<u64>,
    /// Cached extra descend bits beyond `base.descend_bits` for table reuse.
    pub(super) cached_extra_descend: DescendBits,
    /// Cached `descend_unknown` flag for table reuse.
    pub(super) cached_descend_unknown: Flag,
    /// Per-rule flags marking whether at least one emit clause was admitted.
    pub(super) rule_has_emit: Vec<Flag>,
    /// Per-rule flags marking whether Phase-1 produced at least one hit.
    pub(super) hit_rules: Vec<Flag>,
    /// File-level semantic summary queried lazily during `prepare_tables`.
    pub(super) last_semantic_summary: FileSemanticSummary,
    /// Raised when at least one clause remains admitted after post-parse kind and semantic pruning.
    pub(super) has_any_active_clauses: Flag,
}

/// Reusable per-worker screening scratch owned outside stateless [`ScreenerServicePort`].
pub struct ScreenerScratch(pub(super) ScreenWorkerScratch);

impl std::fmt::Debug for ScreenerScratch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScreenerScratch").finish_non_exhaustive()
    }
}

impl ScreenerScratch {
    /// Allocate fresh empty per-worker screening scratch buffers.
    #[must_use]
    pub fn empty() -> Self {
        Self(ScreenWorkerScratch {
            admitted: Vec::new(),
            admitted_bits: Vec::new(),
            present_bits: Vec::new(),
            checked_bits: Vec::new(),
            lit_chunk_state: Vec::new(),
            lit_sub_state: Vec::new(),
            ci_present_bits: Vec::new(),
            ci_chunk_scanned: Vec::new(),
            regex_cache: Vec::new(),
            byte_profile: FileByteProfile::empty(),
            file_descend: DescendBits::empty(),
            descend_unknown: Flag::Lowered,
            has_token_roots: Flag::Lowered,
            needs_tokens: Flag::Lowered,
            needs_cfg: Flag::Lowered,
            file_needs_ancestors: Flag::Lowered,
            active_token_roots: Vec::new(),
            active_flat_token_roots: Vec::new(),
            active_tok_spans: Vec::new(),
            has_exact_tok_spans: Flag::Lowered,
            exclude_hit_spans: Vec::new(),
            exclude_rule_hits: Vec::new(),
            exclude_spans_exact: Flag::Lowered,
            has_exclude_hit_spans: Flag::Lowered,
            has_exclude_rule_hits: Flag::Lowered,
            tok_precheck: Vec::new(),
            tok_clause_survived: Vec::new(),
            tok_clause_precheck: Vec::new(),
            precheck_live_chunks: Vec::new(),
            precheck_kind_range: Vec::new(),
            precheck_touched_chunks: Vec::new(),
            precheck_owner_by_kind: Vec::new(),
            precheck_touched_owners: Vec::new(),
            precheck_live_any_chunks: Vec::new(),
            precheck_line_starts: Vec::new(),
            kind_flags: Vec::new(),
            effective_kind_trie: Vec::new(),
            kind_tok_scratch: Vec::new(),
            trie_live: Vec::new(),
            cached_tables_program: 0,
            cached_delta_words: Vec::new(),
            cached_extra_descend: DescendBits::empty(),
            cached_descend_unknown: Flag::Lowered,
            rule_has_emit: Vec::new(),
            hit_rules: Vec::new(),
            last_semantic_summary: FileSemanticSummary::Unsupported,
            has_any_active_clauses: Flag::Lowered,
        })
    }

    /// Inspect the cached `BaseAdmitState::program_id` stored in worker scratch (unit tests only).
    #[cfg(test)]
    pub(crate) const fn cached_tables_program_for_test(&self) -> u64 {
        self.0.cached_tables_program
    }
}
