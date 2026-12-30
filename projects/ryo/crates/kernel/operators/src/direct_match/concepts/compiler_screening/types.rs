//! Screening, regex-optimization, needle, fast-gate, and fused-dispatch value types (zero inherent impls).

use crate::direct_match::concepts::compiler_shape::types::{
    ByteBox, CompilerByte, CompilerBytes, CompilerStr, CompilerString, CompilerText, CostBucket,
    FirstByteMask, KindCodeKey, RarityScore, WordList, WordSlice,
};
use crate::direct_match::concepts::program_ir::schema::CompiledEdge;
use crate::direct_match::concepts::screen_ir::schema::{RegexScreenEntry, ScreenId};
use crate::direct_match::concepts::vm_fused::schema::FusedBucket;
use crate::direct_match::concepts::vm_ir::schema::{
    ClauseId, CompiledNeedle, CompiledRegex, DescendBits, RequiredNeedle,
};
use regex_syntax::hir::{ClassUnicode, Hir};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{Count, Flag, KindBits};
use ryo_relations::description::types::ProviderCapabilities;

/// Pair of rare needle bytes selected for a clause's pre-matcher fast gate.
#[derive(Clone, Copy, Debug)]
pub(crate) struct NeedleBytes {
    /// Primary required byte (`0` if absent).
    pub(crate) first: CompilerByte,
    /// Optional alternate byte forming a 2-byte cover (`0` if single byte).
    pub(crate) second: CompilerByte,
}

/// Quality rank of a candidate fast-gate needle byte pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct NeedlePairRank {
    /// Cover kind (`2` for single byte, `1` for 2-byte cover, `0` for none).
    pub(crate) kind: CostBucket,
    /// Combined rarity score of the chosen bytes.
    pub(crate) score: KindCodeKey,
}

/// Result of searching for a 1- or 2-byte fast-gate needle cover.
#[derive(Clone, Copy, Debug)]
pub(crate) enum NeedlePairChoice {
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
pub(crate) enum UnicodeClass<'a> {
    /// HIR node is not a Unicode character class.
    Absent,
    /// Extracted Unicode character class.
    Found(&'a ClassUnicode),
}

/// Optional list of case-insensitive ASCII words extracted from regex HIR.
pub(crate) enum CiAsciiWords {
    /// Regex is not a simple case-insensitive ASCII word alternation.
    Absent,
    /// Lowercased ASCII words matched by the regex.
    Words(Vec<ByteBox>),
}

/// Result of computing the first-byte mask of a regex HIR subexpression.
pub(crate) enum FirstByteStep {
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
#[derive(Clone, Copy, Debug)]
pub(crate) enum ScreenRemap {
    /// Screening entry was pruned as unused.
    Unmapped,
    /// Compacted screening identifier.
    Mapped(ScreenId),
}

/// Heuristic quality score used to select the best literal screening groups.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct GroupScore {
    /// Minimum literal length across the group.
    pub(crate) min_len: Count,
    /// Structural bonus for single-literal or high-selectivity groups.
    pub(crate) bonus: Count,
    /// Minimum byte rarity score across the group.
    pub(crate) min_rarity: RarityScore,
    /// Inverted group cardinality favoring fewer alternatives.
    pub(crate) inv_count: Count,
}

/// Literal bytes paired with their interned screening identifier during chunking.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ChunkItem<'a> {
    /// Borrowed literal bytes.
    pub(crate) bytes: CompilerBytes<'a>,
    /// Interned screening identifier.
    pub(crate) id: ScreenId,
}

/// Optional specialized regex compiled from an exact pattern optimization.
pub(crate) enum ExactRegexPick {
    /// Pattern could not be lowered to a specialized fast matcher.
    Absent,
    /// Specialized fast compiled regex.
    Fast(CompiledRegex),
}

/// Deduplicated file-level regex screening specification.
#[derive(PartialEq, Eq)]
pub(crate) enum RegexScreenSpec {
    /// Raw regex pattern evaluated against file bytes.
    Pattern(CompilerText),
    /// Case-insensitive ASCII alternation over literal words.
    CiAscii(Box<[ByteBox]>),
    /// Case-insensitive ASCII alternation that also admits escaped forms.
    CiAsciiEscape(Box<[ByteBox]>),
    /// Minimum line-length pre-screen threshold.
    MinLineLen(Count),
}

/// Optional pack-wide suppression comment grammar specification.
pub(crate) enum CommentSpec {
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

/// Exact screen-pruning counters recorded during unscreened-pack pruning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PruneStats {
    /// Clauses whose literal screens were completely dropped.
    pub(crate) pruned_literal_clauses: Count,
    /// Clauses whose literal screens were narrowed to lazy high-selectivity groups.
    pub(crate) lazy_recovered_clauses: Count,
    /// Clauses that had one or more regex screens dropped.
    pub(crate) pruned_regex_clauses: Count,
    /// Total literal screen groups dropped across all clauses.
    pub(crate) pruned_literal_groups: Count,
    /// Total regex screen references dropped across all clauses.
    pub(crate) pruned_regex_refs: Count,
}

/// Output of unscreened-pack pruning: lazy-recovered clause indices plus exact pruning counts.
pub(crate) struct PruneOutcome {
    /// Clause indices where lazy literal recovery was applied.
    pub(crate) lazy_recovered: FxHashSet<Count>,
    /// Exact screen-pruning counters recorded during pruning.
    pub(crate) stats: PruneStats,
}

/// Canonical deduplication key for hoisted scoped ancestor guards.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ScopedGuardKey(pub(crate) Box<str>);

/// Dense bit index (`0..64`) assigned to one hoisted scoped ancestor guard.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ScopedGuardBit(pub(crate) u8);

/// 256-bit byte membership mask stored as four 64-bit words.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ByteMask256(pub(crate) [u64; 4]);

/// 32-bit ASCII control-byte mask (`0x00..0x20`) packed for whole-file screening.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ControlMask(pub(crate) u32);

/// Owned growable byte scratch buffer wrapped for domain clarity.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ByteVec(pub(crate) Vec<u8>);

/// Borrowed slice of pattern strings passed into `CompiledByteRegexSet::build`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct PatternRefSlice<'a>(pub(crate) &'a [&'a str]);

/// Owned vector of borrowed byte slices passed into `CompiledAsciiCiMultiNeedle::build`.
#[repr(transparent)]
#[derive(Clone, Debug)]
pub(crate) struct ByteSliceScratch<'a>(pub(crate) Vec<&'a [u8]>);

/// Borrowed slice of binding-root flags indexed by draft clause ordinal.
#[repr(transparent)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct BindingRootSlice<'a>(pub(crate) &'a [Flag]);

/// Borrowed slice of exact-source word groups from `VmOp::CheckSource`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct SourceGroups<'a>(pub(crate) &'a [Box<[Box<[u8]>]>]);

/// Owned vector of `(owner_kind, clause_id)` entries feeding `OwnerKindMap::from_entries`.
#[repr(transparent)]
#[derive(Debug)]
pub(crate) struct OwnerKindEntries(pub(crate) Vec<(KindBits, ClauseId)>);

/// Owned vector of `(exact_word, clause_id)` entries feeding `ExactClauseMap::from_entries`.
#[repr(transparent)]
#[derive(Debug)]
pub(crate) struct ExactClauseEntries(pub(crate) Vec<(Box<[u8]>, ClauseId)>);

/// Owned vector of `(min_len, clause_id)` entries feeding `MinLenIndex::from_entries`.
#[repr(transparent)]
#[derive(Debug)]
pub(crate) struct MinLenEntries(pub(crate) Vec<(u16, ClauseId)>);

/// Owned vector of `(excluded_prefix, clause_id)` entries feeding `ExcludePrefixIndex::from_entries`.
#[repr(transparent)]
#[derive(Debug)]
pub(crate) struct ExcludePrefixEntries(pub(crate) Vec<(Box<[u8]>, ClauseId)>);

/// Owned vector of `(line_number, clause_id)` entries feeding `ExactLineMap::from_entries`.
#[repr(transparent)]
#[derive(Debug)]
pub(crate) struct ExactLineEntries(pub(crate) Vec<(usize, ClauseId)>);

/// Borrowed literal alternatives extracted from an HIR node without cloning.
pub(crate) enum LitAltSlices<'a> {
    /// Expression is not a bounded literal alternation.
    Absent,
    /// Borrowed literal byte slices from the HIR.
    Alts(Vec<CompilerBytes<'a>>),
}

/// Result of extracting a pure-ASCII character class bitmask from an HIR node.
#[derive(Clone, Copy, Debug)]
pub(crate) enum AsciiClassMask {
    /// Node is not a pure-ASCII character class.
    Absent,
    /// Extracted 128-bit ASCII membership bitmask.
    Mask(FirstByteMask),
}

/// Worklist frame for iterative case-insensitive ASCII word scanning.
pub(crate) enum CiScanFrame<'a> {
    /// Inspect an HIR node independently (with an empty current-word buffer).
    Node(&'a Hir),
    /// Continue scanning consecutive parts of a `Concat` into the shared current-word buffer.
    Concat(&'a [Hir]),
}

/// Reusable iterative scanner state finding the longest required contiguous CI ASCII word.
pub(crate) struct CiWordScanner<'a> {
    /// Reusable DFS worklist stack.
    pub(crate) stack: Vec<CiScanFrame<'a>>,
    /// Active contiguous lowercased ASCII byte run.
    pub(crate) cur: ByteVec,
    /// Raised once at least one ASCII alphabetic byte has been appended to `cur`.
    pub(crate) cur_has_alpha: Flag,
    /// Raised while every byte in `cur` satisfies `is_ci_word_char`.
    pub(crate) cur_all_word_chars: Flag,
    /// Longest alphabetic lowercased ASCII byte run found so far.
    pub(crate) best: ByteVec,
    /// Raised if every byte in `best` satisfies `is_ci_word_char`.
    pub(crate) best_all_word_chars: Flag,
    /// Raised when the last literal append succeeded.
    pub(crate) last_extended: Flag,
}

/// Continuation frame for iterative first-byte HIR evaluation.
#[derive(Clone, Copy)]
pub(crate) enum FirstByteCont<'a> {
    /// Forces the returned sub-expression result to be nullable (`rep.min == 0`).
    ForceNullable,
    /// Pending concatenation tail with accumulated first-byte mask so far.
    Concat {
        /// Remaining concatenation siblings to inspect if the current child is nullable.
        rest: &'a [Hir],
        /// Union of first-byte masks from earlier nullable siblings.
        mask: FirstByteMask,
    },
    /// Pending alternation tail with accumulated first-byte mask and nullability.
    Alt {
        /// Remaining alternation branches to evaluate.
        rest: &'a [Hir],
        /// Union of first-byte masks from completed branches.
        mask: FirstByteMask,
        /// Raised if any completed branch was nullable.
        nullable: Flag,
    },
}

/// Current state machine transition for iterative first-byte evaluation.
pub(crate) enum FirstByteWork<'a> {
    /// Evaluate the HIR node `hir`.
    Eval(&'a Hir),
    /// Return an exact ASCII first-byte mask and nullability to the top continuation.
    Return {
        /// Exact ASCII first-byte mask.
        mask: FirstByteMask,
        /// Whether the sub-expression can match empty.
        nullable: Flag,
    },
}

/// Iterative first-byte HIR evaluation state moved by value through step functions.
pub(crate) struct FirstByteWalker<'a> {
    /// Continuation frames for pending concatenation, alternation, and nullable repetitions.
    pub(crate) stack: Vec<FirstByteCont<'a>>,
    /// Next work item to execute.
    pub(crate) work: FirstByteWork<'a>,
    /// Raised when arbitrary bytes may start the expression.
    pub(crate) unbounded: Flag,
}

/// Continuation frame for iterative 256-bit first-byte collection.
pub(crate) enum FirstBytesCont<'a> {
    /// Short-circuit OR over remaining concatenation siblings.
    Concat(&'a [Hir]),
    /// Short-circuit AND over remaining alternation branches.
    Alt(&'a [Hir]),
}

/// State transition for iterative 256-bit first-byte collection.
pub(crate) enum FirstBytesWork<'a> {
    /// Evaluate an HIR node and update the 256-bit first-byte mask.
    Eval(&'a Hir),
    /// Return a hit/miss flag to the top continuation.
    Return(Flag),
}

/// Result of collecting the 256-bit first-byte mask of an unanchored HIR.
#[derive(Clone, Copy)]
pub(crate) struct FirstBytesResult {
    /// Raised when at least one guaranteed first byte was collected.
    pub(crate) hit: Flag,
    /// Collected 256-bit first-byte mask.
    pub(crate) mask: ByteMask256,
}

/// Newly interned CI words and assigned `ScreenId`s produced by `intern_ci_words`.
pub(crate) struct CiInternResult {
    /// Lowercased words to append onto the pack's `ci_words` table.
    pub(crate) new_words: Vec<ByteBox>,
    /// Assigned `ScreenId`s corresponding to the input words.
    pub(crate) ids: Box<[ScreenId]>,
}

/// Result of attempting to lower a Unicode character class into a fast non-printable screen.
pub(crate) enum CharClassScreen {
    /// Lowered into a `RegexScreenEntry::CharClass`.
    Entry(RegexScreenEntry),
    /// Class matches common ASCII printable/whitespace bytes and requires general handling.
    NotSpecialized,
}

/// Classification of an unanchored root HIR for whole-file pre-parse screening.
pub(crate) enum WholeFileRegexScreen {
    /// Pattern cannot use a fast whole-file pre-parse screen.
    Skip,
    /// Pattern lowers to a specialized non-NFA screen (`AsciiMask`, `CharClass`, or `NonPrintable`).
    Specialized,
    /// Pattern lowers to `RegexScreenEntry::General`, paired with hoisted required literal words.
    GeneralWithLiterals(WordList),
}

/// Precomputed inverted grammar reachability index from descendant kind to ancestor root bitsets.
pub(crate) struct GrammarReachIndex {
    /// Bitset of grammar root kinds present in the grammar table (for kinds `< KIND_MASK_BITS`).
    pub(crate) defined_roots: DescendBits,
    /// Map from descendant kind code to the bitset of grammar roots that can reach it.
    pub(crate) can_reach: FxHashMap<KindBits, DescendBits>,
    /// Whether the input grammar table was non-empty.
    pub(crate) has_grammar: Flag,
}

/// Active frame for iterative post-order needle lifting over a `CompiledShape` subtree.
pub(crate) struct LiftFrame {
    /// Detached child edges of the current shape.
    pub(crate) edges: Box<[CompiledEdge]>,
    /// Index of the next child edge to visit.
    pub(crate) cursor: Count,
    /// Isolated accumulated local needles for this shape.
    pub(crate) local: Vec<RequiredNeedle>,
    /// Raised if this shape's needles should be lifted into its parent's local list.
    pub(crate) lift_to_parent: Flag,
}

/// Reusable iterative post-order needle collector and lifter state for `CompiledShape` trees.
pub(crate) struct NeedleLifter {
    /// Provider language capabilities governing raw-byte fact needle soundness.
    pub(crate) capabilities: ProviderCapabilities,
    /// Reusable buffer for building bounded disjunction needle slices.
    pub(crate) scratch: Vec<CompiledNeedle>,
    /// Active isolated local-needle buffer populated for the current shape.
    pub(crate) active_local: Vec<RequiredNeedle>,
    /// Reusable scratch buffer for fact-test disjunction needle slices.
    pub(crate) fact_alts: Vec<CompiledNeedle>,
    /// Reusable scratch buffer for deduplicated rare decoded bytes.
    pub(crate) fact_rares: ByteVec,
    /// Reusable scratch buffer for HIR literal extraction on decoded regexes.
    pub(crate) fact_hir_needles: Vec<RequiredNeedle>,
    /// Raised when the last bounded byte-set needle group was accepted.
    pub(crate) last_added: Flag,
}

/// Outcome of the fast single-byte cover pass before searching 2-byte covers.
#[derive(Clone, Copy)]
pub(crate) enum SingleCoverOutcome {
    /// Exact single-byte cover or impossible empty needle group already decided.
    Decided(NeedlePairChoice),
    /// No single byte covers all alternatives; `alt_masks` is populated for 2-byte cover search.
    NeedsPair,
}

/// Reusable scratch buffers moved by value while selecting a 1- or 2-byte fast-gate cover.
pub(crate) struct NeedlePairWork {
    /// Per-alternative 256-bit byte membership masks.
    pub(crate) alt_masks: Vec<ByteMask256>,
    /// Reusable deduplicated candidate cover byte buffer.
    pub(crate) cands: ByteVec,
    /// Outcome produced by the most recent single-byte or pair-cover search.
    pub(crate) outcome: SingleCoverOutcome,
}

/// Action taken once a token shape's `source_one_of` sets prove it forces a needle byte.
pub(crate) enum TwiceForceAction<'a> {
    /// Token is the first forced occurrence; inspect its positive sibling token edges next.
    InspectSiblings(&'a [CompiledEdge]),
    /// Token is a sibling of an already-forced token; immediately proves two distinct occurrences.
    ConfirmTwice,
}

/// Single unified worklist item for `requires_byte_twice`.
pub(crate) enum TwiceTask<'a> {
    /// Descend through positive child/field/descendant edges.
    Descend(&'a [CompiledEdge]),
    /// Check whether any positive sibling token edge forces the target byte.
    CheckSiblings(&'a [CompiledEdge]),
    /// Test whether any `source_one_of` word set forces the target byte, then execute `action`.
    CheckForceSets {
        /// Remaining `source_one_of` sets to check on the token shape.
        sets: SourceGroups<'a>,
        /// Follow-up action when a set forces the target byte.
        action: TwiceForceAction<'a>,
    },
}

/// Whether a `FusedBucket` already filters candidates by an explicit syntax kind.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum BucketScope {
    /// Bucket already selects an explicit token kind.
    KindIndexed,
    /// Bucket carries no kind discriminator; undiscriminated clauses are rejected at compile time.
    Unkinded,
}

/// Partitioned line-root dispatch buckets covering self, `Prev`, and `Next` line discriminators.
pub(crate) struct LineDispatchBuckets {
    /// Clauses discriminated on the matched line itself.
    pub(crate) current: FusedBucket,
    /// Clauses discriminated on the immediately preceding line (`Prev` -> target `i + 1`).
    pub(crate) prev: FusedBucket,
    /// Clauses discriminated on the immediately following line (`Next` -> target `i - 1`).
    pub(crate) next: FusedBucket,
}

/// Tracks Unicode case-fold characters that must be included alongside ASCII literals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct UnicodeFoldFlags {
    /// Whether U+212A (KELVIN SIGN) may match an extracted literal class.
    pub(crate) kelvin: Flag,
    /// Whether U+017F (LATIN SMALL LETTER LONG S) may match an extracted literal class.
    pub(crate) long_s: Flag,
}

/// Selectivity tier used to partition fused `RegexSet` chunks.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ChunkTier {
    /// Required ASCII literals with minimum length `>= 3` (highest SIMD selectivity).
    AsciiLitLong,
    /// Required ASCII literals with minimum length `1..=2`.
    AsciiLitShort,
    /// Requires at least one ASCII non-whitespace byte, no bounded literal set.
    AsciiNonWs,
    /// General regex (may match non-ASCII / whitespace-only inputs).
    General,
}

/// Metadata shared by all patterns packed into a single fused `RegexSet` chunk.
#[derive(Clone, Copy)]
pub(crate) struct ChunkMeta {
    /// Selectivity tier governing prefilter construction.
    pub(crate) tier: ChunkTier,
    /// Whether every pattern in the chunk requires an ASCII non-whitespace byte.
    pub(crate) ascii_non_ws: Flag,
    /// Whether every pattern in the chunk requires a decimal digit.
    pub(crate) needs_digit: Flag,
    /// Unicode fold characters required alongside extracted ASCII literals.
    pub(crate) folds: UnicodeFoldFlags,
}

/// Leaf predicate evaluated during iterative HIR boolean traversal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HirLeafPredicate {
    /// Requires at least one decimal digit (ASCII `0..=9` or Unicode `\p{Nd}`).
    NeedsDigit,
    /// Requires at least one ASCII non-whitespace byte.
    NeedsAsciiNonWs,
}

/// Iterative post-order step for evaluating AND/OR boolean predicates over HIR trees.
pub(crate) enum HirBoolStep<'a> {
    /// Evaluate `hir` and push its `Flag` result onto the value stack.
    Eval(&'a Hir),
    /// Pop two `Flag` values and push their logical OR (`Concat` semantics).
    Or,
    /// Pop two `Flag` values and push their logical AND (`Alternation` semantics).
    And,
}

/// Borrowed or owned raw-byte pattern text carried through fused dispatch analysis.
pub(crate) enum PatternText<'a> {
    /// Borrowed regex pattern string slice.
    Borrowed(CompilerStr<'a>),
    /// Owned synthesized regex pattern string.
    Owned(CompilerString),
}

/// Flat contiguous byte-word buffer avoiding per-word `Vec` allocations during Cartesian joins.
pub(crate) struct FusedWordBuf {
    /// Concatenated byte payloads for all stored words.
    pub(crate) data: ByteVec,
    /// Exclusive end offset of each word in `data`.
    pub(crate) ends: Vec<Count>,
}

/// Cohesive bundle of extracted words together with their required Unicode fold flags.
pub(crate) struct WordRun {
    /// Extracted required word buffer.
    pub(crate) words: FusedWordBuf,
    /// Unicode fold characters required alongside `words`.
    pub(crate) folds: UnicodeFoldFlags,
}

/// Pattern metadata extracted prior to fused chunk sorting and packing.
pub(crate) struct AnalyzedPattern<'a> {
    /// Original or synthesized byte-regex pattern string.
    pub(crate) pat: PatternText<'a>,
    /// Clause ordinal owning this pattern.
    pub(crate) cid: ClauseId,
    /// Assigned selectivity tier.
    pub(crate) tier: ChunkTier,
    /// Whether every match requires an ASCII non-whitespace byte.
    pub(crate) ascii_non_ws: Flag,
    /// Whether every match requires a decimal digit.
    pub(crate) needs_digit: Flag,
    /// Extracted lowercase ASCII prefilter literals stored flat in a `FusedWordBuf`.
    pub(crate) literals: FusedWordBuf,
    /// Unicode fold flags required by `literals`.
    pub(crate) folds: UnicodeFoldFlags,
}

/// Best candidate literal run accumulated while scanning a `Concat` sequence.
pub(crate) enum BestExtract {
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

/// Single-pass bottom-up node result distinguishing exact sets from non-exact required sets.
pub(crate) enum NodeExtract {
    /// Extraction failed or exceeded the literal budget.
    None,
    /// Node matches only these lowercase ASCII / exact UTF-8 words (safe to concatenate).
    Exact(WordRun),
    /// Node requires one of these substrings, but cannot be concatenated with neighbors.
    Required(WordRun),
}

/// Accumulated union state across completed alternation branches.
pub(crate) enum AltAcc {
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
pub(crate) struct ConcatProgress<'a> {
    /// Concatenation child nodes.
    pub(crate) subs: &'a [Hir],
    /// Index of the current or next child to process.
    pub(crate) idx: Count,
    /// Best required literal run observed so far in this concatenation.
    pub(crate) best: BestExtract,
    /// Active contiguous exact-atom run.
    pub(crate) cur: WordRun,
    /// Raised only while every visited child was exact and no Cartesian overflow occurred.
    pub(crate) all_exact: Flag,
}

/// Explicit stack frame for single-pass iterative required-literal extraction over HIR trees.
pub(crate) enum ReqFrame<'a> {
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

/// Single-pass iterative required-literal extraction state.
pub(crate) struct ReqState<'a> {
    /// Maximum number of candidate words permitted per node.
    pub(crate) limit: Count,
    /// Explicit work stack of pending HIR extraction frames.
    pub(crate) stack: Vec<ReqFrame<'a>>,
    /// Value stack holding completed child results.
    pub(crate) results: Vec<NodeExtract>,
    /// Reusable scratch buffer for set union and Cartesian concatenation.
    pub(crate) scratch: FusedWordBuf,
}

/// Structural discriminator extracted from a token-root or line-root clause.
pub(crate) enum ClauseDiscriminator<'a> {
    /// Exact byte-slice membership (indexed into O(1) `ExactClauseMap`).
    Exact(WordSlice<'a>),
    /// Borrowed root regex pattern string (indexed into fused `RegexSet` chunks).
    BorrowedRegex(CompilerStr<'a>),
    /// Synthesized byte regex pattern string (indexed into fused `RegexSet` chunks).
    OwnedRegex(CompilerString),
    /// Arbitrary-length negative prefix (`!hay.starts_with(prefix)` -> `ExcludePrefixIndex`).
    ExcludePrefix(CompilerBytes<'a>),
    /// Positive minimum byte length (`min_len >= 1` -> `MinLenIndex`).
    MinLen(KindCodeKey),
    /// Exact 1-based line number (`CheckLine { exact: Exact(n) }` -> `ExactLineMap`).
    ExactLine(Count),
    /// Owning AST node kind mask for AST-owned token roots (`OwnerKindMap`).
    OwnerKinds(&'a KindMask),
    /// No lexical, length, prefix-exclusion, line-number, or owner-kind discriminator was found.
    None,
}

/// Neighbor-line discriminator extracted from a positive `Prev` or `Next` line edge.
pub(crate) enum LineNeighborDiscriminator<'a> {
    /// No positive `Prev` or `Next` line discriminator exists.
    None,
    /// Discriminated on the immediately preceding line (`Prev` -> target `line_idx + 1`).
    Prev(ClauseDiscriminator<'a>),
    /// Discriminated on the immediately following line (`Next` -> target `line_idx - 1`).
    Next(ClauseDiscriminator<'a>),
}

/// Closed selection state for an exact byte-slice membership set.
#[derive(Clone, Copy)]
pub(crate) enum ExactSelection<'a> {
    /// No exact word set found yet.
    Absent,
    /// Smallest exact word set selected so far.
    Selected(WordSlice<'a>),
}

/// Closed selection state for a primary regex discriminator (zero-allocation during scanning).
#[derive(Clone, Copy)]
pub(crate) enum RegexSelection<'a> {
    /// No regex discriminator found yet.
    Absent,
    /// Borrowed regex pattern string.
    Borrowed(CompilerStr<'a>),
    /// Anchored byte prefix deferred until finalization.
    Prefix(CompilerBytes<'a>),
    /// Compiled regex deferred until finalization.
    Compiled(&'a CompiledRegex),
}

/// Closed selection state for an arbitrary-length excluded prefix.
#[derive(Clone, Copy)]
pub(crate) enum ExcludePrefixSelection<'a> {
    /// No excluded prefix found yet.
    Absent,
    /// Excluded byte prefix selected from `VmOp::ExcludePrefix`.
    Prefix(CompilerBytes<'a>),
}

/// Closed selection state for a 1-based exact line number.
#[derive(Clone, Copy)]
pub(crate) enum ExactLineSelection {
    /// No exact line-number constraint found yet.
    Absent,
    /// Required 1-based line number.
    Line(Count),
}

/// Accumulated root-level discriminator candidates scanned from VM operations.
pub(crate) struct RootDiscriminators<'a> {
    /// Smallest exact byte-slice membership set found on the inspected register.
    pub(crate) best_exact: ExactSelection<'a>,
    /// Primary regex discriminator found on the inspected register.
    pub(crate) best_regex: RegexSelection<'a>,
    /// Arbitrary-length excluded prefix found on the inspected register.
    pub(crate) exclude_prefix: ExcludePrefixSelection<'a>,
    /// Exact 1-based line number found on the inspected register.
    pub(crate) exact_line: ExactLineSelection,
}

/// Optional synthesized raw-byte regex pattern derived from required needles.
pub(crate) enum SynthesizedPattern {
    /// No empty-free required needle group was available.
    Absent,
    /// Synthesized raw-byte regex string.
    Pattern(CompilerString),
}

/// Accumulated discriminator entries ready to materialize into a `FusedBucket`.
pub(crate) struct BucketWork<'a> {
    /// Exact byte-slice lookup entries.
    pub(crate) exact_entries: ExactClauseEntries,
    /// Positive regex patterns to group into fused `RegexSet` chunks.
    pub(crate) indexed: Vec<AnalyzedPattern<'a>>,
    /// Positive minimum-byte-length entries (`min_len >= 1`).
    pub(crate) min_len_entries: MinLenEntries,
    /// Arbitrary-length negative-prefix entries.
    pub(crate) exclude_prefix_entries: ExcludePrefixEntries,
    /// Exact 1-based line-number entries.
    pub(crate) exact_line_entries: ExactLineEntries,
    /// Owner AST-kind entries (`OwnerKindMap`).
    pub(crate) owner_kind_entries: OwnerKindEntries,
    /// Kind-discriminated clauses (strictly `BucketScope::KindIndexed`).
    pub(crate) kind_only: Vec<ClauseId>,
    /// Raised when the most recent discriminator push recorded a non-`None` discriminator.
    pub(crate) last_pushed: Flag,
}
