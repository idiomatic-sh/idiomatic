//! Passive data types and reusable per-worker screening scratch.

use crate::direct_match::concepts::program_ir::schema::BaseAdmitState;
use crate::direct_match::concepts::screen_ir::schema::{
    ChunkSlot, CiLiteralChunk, LiteralChunk, LiteralLane, RegexScreenEntry,
};
use crate::direct_match::concepts::vm_ir::schema::{
    BitWord, ClauseId, DescendBits, KindFlagBits, KindTokCount, SourceBytes, TrieId,
};
use crate::direct_match::schema::{DirectProgram, RuleOrdinal};
use ryo_language::walk::concepts::syntax_tree::schema::{
    FileSemanticSummary, KindMask, SyntaxToken, SyntaxTokenList, TokenSelection,
};
use ryo_language::{ByteSpan, Count, Flag, KindBits};

/// Private element alias matching `LiveChunkList::Precomputed(&[usize])`.
type PrecheckChunkSlot = usize;

/// Transparent 128-bit ASCII byte bitmask (`0..128`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct AsciiByteMask(pub(super) u128);

/// Transparent 128-bit high-byte bitmask (`128..256`, shifted by `-128`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct HighByteMask(pub(super) u128);

/// Transparent 32-bit ASCII control-byte bitmask (`0..32`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct ControlByteMask(pub(super) u32);

/// Transparent byte offset inside a screened file buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(transparent)]
pub(super) struct ScreenByteOffset(pub(super) usize);

/// Transparent byte length of a single source line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(transparent)]
pub(super) struct LineLen(pub(super) usize);

/// Transparent 64-bit SWAR lane word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct SwarWord(pub(super) u64);

/// Transparent 32-byte SWAR chunk block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct SwarBlock(pub(super) [u8; 32]);

/// Transparent four-word `[u64; 4]` SWAR lane quad.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct SwarQuad(pub(super) [u64; 4]);

/// Transparent two-word `[u64; 2]` 128-bit ASCII or UTF-8 lead-byte mask.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct AsciiMaskPair(pub(super) [u64; 2]);

/// Transparent single needle byte for SIMD `memchr`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct ByteNeedle(pub(super) u8);

/// Transparent count of bytes (`0..=3`) in a `NeedleBatch`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct NeedleCount(pub(super) usize);

/// Batch of up to three byte needles extracted from a byte bitmask.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct NeedleBatch {
    /// Number of valid entries in `needles` (`0..=3`).
    pub(super) count: NeedleCount,
    /// Extracted byte values in `needles[..count.0]`.
    pub(super) needles: [ByteNeedle; 3],
}

/// Result of a SIMD `memchr`/`memchr2`/`memchr3` search.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ByteFind {
    /// First matching byte offset inside the searched slice.
    Found(ScreenByteOffset),
    /// None of the queried bytes appear in the searched slice.
    Absent,
}

/// Outcome of pre-checking a `RegexScreenEntry::CharClass` against `FileByteProfile`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CharClassProfileHit {
    /// A matching ASCII control byte was already observed (guaranteed match).
    ControlByte,
    /// No control byte matched, but a matching UTF-8 lead byte exists (verify Unicode scalar ranges).
    MayHaveUnicode,
    /// Neither a matching control byte nor any matching UTF-8 lead byte exists in the file.
    Absent,
}

/// Accumulated rare-control and high-byte masks updated by cold SWAR block inspection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RareHighMasks {
    /// Observed rare ASCII control bytes (`0..32` excluding `\t`/`\n`/`\r`).
    pub(super) rare_ctrl: ControlByteMask,
    /// Observed high bytes (`128..256`, shifted by `-128`).
    pub(super) present_high: HighByteMask,
}

/// Unit-test snapshot of a full SWAR `FileByteProfile` scan.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ByteProfileSnapshot {
    /// Observed rare ASCII control-byte mask.
    pub(super) rare_ctrl_mask: ControlByteMask,
    /// Raised when any byte `>= 0x80` was observed.
    pub(super) has_non_ascii: Flag,
    /// Maximum observed single-line length in bytes.
    pub(super) max_line_len: LineLen,
}

/// Transparent index into `precheck_live_chunks`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct PrecheckPoolStart(pub(super) u32);

/// Transparent slice length inside `precheck_live_chunks`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct PrecheckPoolLen(pub(super) u16);

/// Transparent index into `node_token_dispatch` / `precheck_kind_range` by token kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct TokenKindIndex(pub(super) usize);

/// Transparent index into a 64-bit word bitset slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct WordIndex(pub(super) usize);

/// Transparent raw 64-bit bitset mask word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct RawBitMask(pub(super) u64);

/// Transparent `BaseAdmitState::program_id` cache tag (`0` = invalid).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct ProgramCacheId(pub(super) u64);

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

/// Transparent token-kind bucket count for precheck scratch resets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct KindBucketCount(pub(super) usize);

/// Transparent count of leading `DescendBits` words to bitwise-OR.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct DescendWordCount(pub(super) usize);

/// Transparent exclusive byte-end threshold for owner-kind precheck summaries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(transparent)]
pub(super) struct MaxEndOffset(pub(super) u32);

/// Transparent 16-word packed owner AST kind mask buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct OwnerKindWords(pub(super) [u64; 16]);

/// Scan state for a lazy 2-level SIMD Teddy literal chunk or 8-needle sub-chunk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LitChunkState {
    /// Chunk has not yet been scanned against the current file.
    Unscanned,
    /// Chunk-level Teddy proved zero patterns in this chunk occur in the file.
    AllAbsent,
    /// Earliest leftmost match start offset observed in this chunk (`resume_at` for sub-chunk / finder checks).
    HitAt(ScreenByteOffset),
}

/// Scan state for a lazy case-insensitive literal chunk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ChunkScanState {
    /// Chunk has not yet been scanned against the current file.
    Unscanned,
    /// Chunk has already been scanned against the current file.
    Scanned,
}

/// Per-clause eligibility state during AST-owned token-root prechecking.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PrecheckState {
    /// Clause is not scheduled for AST-owned token-root prechecking.
    Inactive,
    /// Clause is active in AST-owned token-root prechecking.
    Active,
}

/// Cached evaluation verdict for a lazy per-file literal finder or regex screen entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    /// Entry has not yet been evaluated for the current file.
    Pending,
    /// Entry matched the current file.
    Matched,
    /// Entry did not match the current file.
    Missed,
}

/// Cached non-ASCII (`>= 0x80`) byte presence resolved lazily via 8-byte SWAR.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FileByteProfile {
    /// Bitmask of ASCII bytes (`0..128`) already resolved via SIMD `memchr`.
    pub(super) ascii_checked: AsciiByteMask,
    /// Bitmask of resolved ASCII bytes (`0..128`) confirmed present in `src`.
    pub(super) ascii_present: AsciiByteMask,
    /// Cached presence of any non-ASCII byte (`>= 0x80`).
    pub(super) non_ascii: NonAsciiState,
    /// Raised once rare ASCII control bytes and `present_high` have been scanned via SWAR.
    pub(super) ctrl_high_scanned: Flag,
    /// Bitmask of observed rare ASCII control bytes (`0..32` excluding `\t`/`\n`/`\r`).
    pub(super) rare_ctrl_mask: ControlByteMask,
    /// Bitmask of observed high bytes (`128..256`, shifted by `-128`).
    pub(super) present_high: HighByteMask,
    /// Byte offset up to which `MinLineLen` `memchr_iter(b'\n')` has scanned.
    pub(super) line_len_cursor: ScreenByteOffset,
    /// Maximum single-line byte length observed within `0..line_len_cursor`.
    pub(super) max_line_len: LineLen,
    /// Raised once `MinLineLen` scanning has reached EOF.
    pub(super) line_len_exhausted: Flag,
    /// Highest byte offset inspected on this file by byte-profile scans.
    pub(super) scanned_up_to: ScreenByteOffset,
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

/// Flat range inside `ScreenWorkerScratch::precheck_live_chunks` for one token kind bucket.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PrecheckChunkRange {
    /// Raised once this token kind's live regex chunks have been computed for the current file.
    pub(super) scanned: Flag,
    /// Raised when at least one active precheck clause is indexed in `bucket.exact_line`.
    pub(super) has_active_line_exact: Flag,
    /// Inclusive start index inside `precheck_live_chunks`.
    pub(super) start: PrecheckPoolStart,
    /// Number of live chunk indices belonging to this token kind.
    pub(super) len: PrecheckPoolLen,
}

/// Per-bucket `O(R + T)` precheck summary for clauses indexed solely by owning AST kind.
#[derive(Clone, Copy, Debug)]
pub(super) struct OwnerBucketPrecheck {
    /// Raised once `bucket.owner_kind` has been summarized for this bucket.
    pub(super) initialized: Flag,
    /// Raised when at least one active owner-kind clause needs neither line-head nor adjacent-same-kind.
    pub(super) has_any: Flag,
    /// Largest `max_end` (`u32::MAX` if unbounded) among active plain owner-kind clauses.
    pub(super) max_any_end: MaxEndOffset,
    /// Raised when at least one active owner-kind clause requires line-head (and not adjacent-same-kind).
    pub(super) has_line_head: Flag,
    /// Largest `max_end` (`u32::MAX` if unbounded) among active line-head owner-kind clauses.
    pub(super) max_line_head_end: MaxEndOffset,
    /// Raised when at least one active owner-kind clause requires adjacent-same-kind (and not line-head).
    pub(super) has_adj: Flag,
    /// Largest `max_end` (`u32::MAX` if unbounded) among active adjacent-same-kind owner-kind clauses.
    pub(super) max_adj_end: MaxEndOffset,
    /// Raised when at least one active owner-kind clause requires both line-head and adjacent-same-kind.
    pub(super) has_adj_line_head: Flag,
    /// Largest `max_end` (`u32::MAX` if unbounded) among active adjacent+line-head owner-kind clauses.
    pub(super) max_adj_line_head_end: MaxEndOffset,
    /// Raised once at least one token in this bucket was observed.
    pub(super) seen_any: Flag,
    /// Smallest `tok.span.end.0` observed among tokens in this bucket.
    pub(super) min_any_end: MaxEndOffset,
    /// Raised once at least one line-head token in this bucket was observed.
    pub(super) seen_line_head: Flag,
    /// Smallest `tok.span.end.0` observed among line-head tokens in this bucket.
    pub(super) min_line_head_end: MaxEndOffset,
    /// Raised once at least one adjacent-same-kind token in this bucket was observed.
    pub(super) seen_adj: Flag,
    /// Smallest `tok.span.end.0` observed among adjacent-same-kind tokens in this bucket.
    pub(super) min_adj_end: MaxEndOffset,
    /// Raised once at least one adjacent-same-kind line-head token in this bucket was observed.
    pub(super) seen_adj_line_head: Flag,
    /// Smallest `tok.span.end.0` observed among adjacent-same-kind line-head tokens in this bucket.
    pub(super) min_adj_line_head_end: MaxEndOffset,
}

/// Borrowed slices of `LiteralScreen::Automaton` for lazy per-group evaluation.
pub(super) struct LiteralTables<'a> {
    /// Length-tiered multi-needle SIMD Teddy chunks scanned lazily at most once per file.
    pub(super) chunks: &'a [LiteralChunk],
    /// Dense per-`ScreenId` execution lane dispatch table (`Chunk` or `ByteProfile`).
    pub(super) lanes: &'a [LiteralLane],
}

/// Borrowed tables of `RegexScreen::Patterns` for lazy per-clause evaluation.
pub(super) struct RegexTables<'a> {
    /// Per-`ScreenId` regex screen entries.
    pub(super) entries: &'a [RegexScreenEntry],
    /// Lazy case-insensitive multi-needle chunks.
    pub(super) ci_chunks: &'a [CiLiteralChunk],
    /// Map from CI word ordinal to owning chunk index.
    pub(super) ci_word_chunk: &'a [ChunkSlot],
}

/// Outcome of filtering Phase-2 exclude clauses for one file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ExcludeActivation {
    /// Raised when at least one exclude clause survived filtering.
    pub(super) any: Flag,
    /// Raised when every surviving exclude clause has `exclude_in_root` set.
    pub(super) all_exclude_in_root: Flag,
}

/// Snapshot of syntax-tree node and token kind presence masks for clause filtering.
#[derive(Clone, Copy, Debug)]
pub(super) struct TreeKindMasks {
    /// Raised when the syntax tree supports absent-node kind masks.
    pub(super) check_nodes: Flag,
    /// Mask of syntax node kinds absent from the parsed tree.
    pub(super) absent_nodes: KindMask,
    /// Raised when token kind filtering is enabled for this file.
    pub(super) check_tokens: Flag,
    /// Raised when the syntax tree provides bulk token kind masks.
    pub(super) has_token_mask: Flag,
    /// Mask of token kinds present in the parsed tree.
    pub(super) present_tokens: KindMask,
    /// Mask of token kinds with adjacent duplicates in the parsed tree.
    pub(super) adjacent_tokens: KindMask,
}

/// Snapshot of bulk token presence/adjacency masks for 64-bit word screening.
#[derive(Clone, Copy, Debug)]
pub(super) struct BulkTokenScreenCtx {
    /// Inverted first 4 words of `present_tokens` for fast missing-kind intersection.
    pub(super) missing_quad: SwarQuad,
    /// Mask of token kinds present in the parsed tree.
    pub(super) present_tokens: KindMask,
    /// Mask of token kinds with adjacent duplicates in the parsed tree.
    pub(super) adjacent_tokens: KindMask,
}

/// Optional previous token kind tracked across `file_tokens(TokenSelection::All)` for adjacency filtering.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PrevTokenKind {
    /// No preceding token has been observed yet.
    None,
    /// Preceding token had this kind.
    Kind(KindBits),
}

/// One streamed file token annotated with whether it is immediately preceded by a same-kind token.
#[derive(Clone, Copy, Debug)]
pub(super) struct ObservedToken {
    /// Streamed token metadata.
    pub(super) tok: SyntaxToken,
    /// Raised when `tok` is immediately preceded by a same-kind token (or significant token).
    pub(super) adjacent_same_kind: Flag,
}

/// Whether a prechecked file token matched at least one candidate AST-owned token-root clause.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TokenHitState {
    /// No candidate clause has matched this token yet.
    Unmatched,
    /// At least one candidate clause matched this token.
    Matched,
}

/// Pre-scanned byte classification flags for fused `RegexSet` chunks during precheck.
#[derive(Clone, Copy, Debug)]
pub(super) struct PrecheckSliceClasses {
    /// Raised when the slice contains at least one ASCII non-whitespace byte.
    pub(super) has_ascii_non_ws: Flag,
    /// Raised when the slice contains an ASCII or UTF-8 digit lead byte.
    pub(super) has_digit: Flag,
}

/// Borrowed per-file table preparation context pairing worker scratch with one syntax tree.
pub(super) struct TablePrepareCtx<'a, T> {
    /// Reusable per-worker screening scratch buffers.
    pub(super) scratch: &'a mut ScreenWorkerScratch,
    /// Borrowed live syntax tree for kind-mask, semantic-summary, and token-stream queries.
    pub(super) tree: &'a T,
}

/// Borrowed per-token precheck context keeping `PrecheckDispatchState::dispatch_bucket` compact.
pub(super) struct PrecheckTokenCtx<'a> {
    /// Streamed token and adjacency metadata currently under precheck.
    pub(super) observed: ObservedToken,
    /// Raw bytes of `observed.tok`.
    pub(super) tbytes: SourceBytes<'a>,
    /// Full file source bytes.
    pub(super) source: SourceBytes<'a>,
    /// Compiled pack program.
    pub(super) program: &'a DirectProgram,
}

/// Mutable split-borrowed precheck tables and hit status for one token bucket dispatch (zero clone).
pub(super) struct PrecheckDispatchState<'a> {
    /// Per-clause eligibility state for active AST-owned token roots.
    pub(super) clause_precheck: &'a [PrecheckState],
    /// Per-clause survival flags updated when a candidate token matches.
    pub(super) clause_survived: &'a mut [Flag],
    /// Whether the token matched at least one candidate clause so far.
    pub(super) tok_matched: TokenHitState,
}

/// Mutable accumulator tracking AST-owned and flat token-root plan state during screening.
#[derive(Clone, Copy, Debug)]
pub(super) struct PlanState {
    /// Raised when at least one AST-owned token-root clause is active.
    pub(super) check_tokens: Flag,
    /// Kind mask required by AST-owned token-root clauses.
    pub(super) tok_mask: KindMask,
    /// Raised when any AST-owned token-root clause requires `TokenSelection::All`.
    pub(super) tok_whole: Flag,
    /// Union of owner AST kinds (packed as 16 words) required by active AST-owned token-root clauses.
    pub(super) owner_kind_words: OwnerKindWords,
    /// Raised when at least one active AST-owned token-root clause allows any owner kind.
    pub(super) all_owners_eligible: Flag,
    /// Raised when at least one flat token-root clause is active.
    pub(super) has_flat: Flag,
    /// Kind mask required by flat token-root clauses.
    pub(super) flat_mask: KindMask,
    /// Raised when any flat token-root clause requires `TokenSelection::All`.
    pub(super) flat_whole: Flag,
    /// Kind mask of tokens to precheck from the file token stream.
    pub(super) precheck_mask: KindMask,
    /// Subset of `precheck_mask` having at least one active clause WITHOUT `require_adjacent_same_kind`.
    pub(super) non_adj_precheck_mask: KindMask,
    /// Subset of `precheck_mask` having at least one active `AdjacentSameKind::Prior` clause.
    pub(super) prior_adj_mask: KindMask,
    /// Raised when at least one active clause requires `AdjacentSameKind::Prior`.
    pub(super) any_prior_adj: Flag,
    /// Raised when at least one active clause requires `AdjacentSameKind::Prev`.
    pub(super) any_prev_adj: Flag,
    /// Raised when at least one active clause has `AdjacentSameKind::None`.
    pub(super) any_non_adj: Flag,
    /// Raised when at least one AST-owned token-root clause requires prechecking.
    pub(super) any_precheck: Flag,
    /// Raised when at least one active AST-owned token-root clause is a wildcard token root (`kinds.is_empty()`).
    pub(super) any_wildcard_precheck: Flag,
    /// Raised when at least one active wildcard precheck clause is indexed in `node_any_token_dispatch.exact_line`.
    pub(super) any_bucket_line_exact: Flag,
}

/// Accumulator converting 16 packed `u64` owner-kind words into a `KindMask`.
#[derive(Clone, Copy, Debug)]
pub(super) struct OwnerMaskBuilder {
    /// Accumulated `KindMask` value.
    pub(super) mask: KindMask,
}

/// Cohesive per-file table merger pairing worker scratch with the compiled `BaseAdmitState`.
pub(super) struct TableMerger<'a> {
    /// Reusable per-worker screening buffers.
    pub(super) scratch: &'a mut ScreenWorkerScratch,
    /// Compiled base-admit tables and deltas for the active program.
    pub(super) base: &'a BaseAdmitState,
}

/// Cohesive per-file token-root plan builder owning mutable scratch and plan accumulator state.
pub(super) struct TokenPlanBuilder<'a> {
    /// Reusable per-worker screening scratch buffers.
    pub(super) scratch: &'a mut ScreenWorkerScratch,
    /// Compiled pack program.
    pub(super) program: &'a DirectProgram,
    /// Accumulated per-file token-root plan state.
    pub(super) state: PlanState,
    /// Owner-kind precheck summary for `node_any_token_dispatch`.
    pub(super) any_owner: OwnerBucketPrecheck,
}

/// Reusable per-worker screening scratch buffers (zero per-file heap churn).
#[derive(Debug)]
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
    /// Raised when at least one clause survived file-level path, glob, or flag guards.
    pub(super) file_guards_matched: Flag,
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
    /// Sorted Phase-1 `(rule, span)` hits for per-clause exclude dispatch pruning.
    pub(super) exclude_rule_hits: Vec<RuleHitSpan>,
    /// Raised when Phase-1 hit spans are exact for Phase-2 exclude pruning.
    pub(super) exclude_spans_exact: Flag,
    /// Raised when `exclude_hit_spans` may be used for subtree pruning.
    pub(super) has_exclude_hit_spans: Flag,
    /// Raised when `exclude_rule_hits` may be used for per-clause exclude pruning.
    pub(super) has_exclude_rule_hits: Flag,
    /// Reusable token buffer for AST-owned token-root prechecking.
    pub(super) tok_precheck: SyntaxTokenList,
    /// Per-clause survival flags during indexed AST-owned token prechecking.
    pub(super) tok_clause_survived: Vec<Flag>,
    /// Per-clause eligibility state for prechecked AST-owned token roots.
    pub(super) tok_clause_precheck: Vec<PrecheckState>,
    /// Reusable flat pool of live regex chunk indices for token-root prechecking.
    pub(super) precheck_live_chunks: Vec<PrecheckChunkSlot>,
    /// Reusable per-token-kind lazy range table into `precheck_live_chunks`.
    pub(super) precheck_kind_range: Vec<PrecheckChunkRange>,
    /// Reusable dirty list of token kinds whose `precheck_kind_range` was populated this file.
    pub(super) precheck_touched_chunks: Vec<TokenKindIndex>,
    /// Reusable per-token-kind `O(R + T)` owner-kind precheck summaries.
    pub(super) precheck_owner_by_kind: Vec<OwnerBucketPrecheck>,
    /// Reusable dirty list of token kinds whose `precheck_owner_by_kind` was populated this file.
    pub(super) precheck_touched_owners: Vec<TokenKindIndex>,
    /// Reusable live regex chunk indices for `node_any_token_dispatch`.
    pub(super) precheck_live_any_chunks: Vec<PrecheckChunkSlot>,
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
    pub(super) cached_tables_program: ProgramCacheId,
    /// Cached masked screened-delta words (`admitted_bits[w] & screened_delta_bits[w]`) for table reuse.
    pub(super) cached_delta_words: Vec<BitWord>,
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

/// Reusable per-worker screening scratch owned outside stateless `ScreenerServicePort`.
#[derive(Debug)]
pub struct ScreenScratch(pub(super) ScreenWorkerScratch);
