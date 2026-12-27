//! Canonical fused multi-clause `RegexSet` + O(1) exact-map + SIMD `AhoCorasick` pre-dispatch builder.

mod hir_analysis;
mod patterns;

use self::hir_analysis::{AnalyzedPattern, ChunkTier, analyze_pattern};
use self::patterns::{
    ClauseDiscriminator, LineNeighborDiscriminator, UnicodeFoldFlags, extract_clause_discriminator,
    extract_line_neighbor_discriminator, push_owner_kind_mask,
};
use crate::direct_match::concepts::vm_ir::fused::{
    ExactLineMap, ExcludePrefixIndex, MinLenIndex, OwnerKindMap,
};
use crate::direct_match::concepts::vm_ir::schema::ClauseFastGate;
use crate::direct_match::concepts::vm_ir::search::{
    CompiledAsciiCiMultiNeedle, CompiledByteRegexSet,
};
use crate::direct_match::concepts::vm_ir::trie::{
    ChunkPrefilter, ExactClauseMap, FusedBucket, FusedRegexChunk,
};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::{ClauseId, CompiledClause};
use ryo_language::{Flag, KindBits};
use std::borrow::Cow;
use std::collections::BTreeSet;

/// Compile-time structural upper bound on undiscriminated same-kind token clauses (`kind_only`).
///
/// Any explicit-kind token bucket whose clauses lack lexical, line-number, length, negative-prefix,
/// and owner-kind discriminators beyond this constant cap is rejected with
/// `DirectCompileError::UnindexableClause`, structurally preventing `O(R * T)` fanout.
const MAX_KIND_ONLY_PER_BUCKET: usize = 8;

/// Whether a `FusedBucket` already filters candidates by an explicit syntax kind.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum BucketScope {
    /// Bucket already selects an explicit token kind (`flat_token_dispatch[tk]`, `node_token_dispatch[tk]`).
    KindIndexed,
    /// Bucket carries no kind discriminator (`line_dispatch`, wildcard token buckets).
    /// Any clause without a genuine lexical, length, negative-prefix, or line-number discriminator
    /// is rejected at compile time with `DirectCompileError::UnindexableClause`.
    Unkinded,
}

/// Partitioned line-root dispatch buckets covering self-discriminated, `Prev`-discriminated, and `Next`-discriminated lines.
pub(super) struct LineDispatchBuckets {
    /// Clauses discriminated on the matched line itself.
    pub(super) current: FusedBucket,
    /// Clauses discriminated on the immediately preceding line (`Prev` -> target `i + 1`).
    pub(super) prev: FusedBucket,
    /// Clauses discriminated on the immediately following line (`Next` -> target `i - 1`).
    pub(super) next: FusedBucket,
}

/// Maximum number of general or long-literal patterns grouped into one fused `RegexSet` chunk.
const MAX_CHUNK_PATTERNS: usize = 16;
/// Maximum number of short-literal patterns grouped into one fused `RegexSet` chunk.
const MAX_SHORT_CHUNK_PATTERNS: usize = 8;
/// Maximum combined pattern byte length per fused `RegexSet` chunk.
const MAX_CHUNK_BYTES: usize = 16_384;
/// Byte length threshold above which a pattern gets its own dedicated chunk.
const LARGE_PATTERN_BYTES: usize = 256;
/// Maximum combined extracted literals allowed per fused chunk prefilter.
const MAX_CHUNK_LITERALS: usize = 2048;
/// UTF-8 encoding of U+212A (KELVIN SIGN), which Unicode-folds to ASCII `k`/`K`.
const KELVIN_SIGN_UTF8: &[u8] = "\u{212a}".as_bytes();
/// UTF-8 encoding of U+017F (LATIN SMALL LETTER LONG S), which Unicode-folds to ASCII `s`/`S`.
const LONG_S_UTF8: &[u8] = "\u{017f}".as_bytes();

/// Metadata shared by all patterns packed into a single fused `RegexSet` chunk.
#[derive(Clone, Copy)]
struct ChunkMeta {
    /// Selectivity tier governing prefilter construction.
    tier: ChunkTier,
    /// Whether every pattern in the chunk requires an ASCII non-whitespace byte.
    ascii_non_ws: Flag,
    /// Whether every pattern in the chunk requires a decimal digit.
    needs_digit: Flag,
    /// Unicode fold characters required alongside extracted ASCII literals.
    folds: UnicodeFoldFlags,
}

/// Compiles a single fused `RegexSet` chunk and its optional SIMD Aho-Corasick prefilter.
fn finalize_chunk<'a>(
    pats: &[&str],
    cids: &[ClauseId],
    meta: ChunkMeta,
    lits: impl Iterator<Item = &'a [u8]>,
) -> Result<FusedRegexChunk, DirectCompileError> {
    let Ok(set) = CompiledByteRegexSet::build(pats, 64 * 1024 * 1024) else {
        return Err(DirectCompileError::InvalidRegex);
    };
    let prefilter = if matches!(
        meta.tier,
        ChunkTier::AsciiLitLong | ChunkTier::AsciiLitShort
    ) {
        let mut slices: Vec<&[u8]> = lits.collect();
        if slices.is_empty() {
            ChunkPrefilter::None
        } else {
            if meta.folds.kelvin == Flag::Raised {
                slices.push(KELVIN_SIGN_UTF8);
            }
            if meta.folds.long_s == Flag::Raised {
                slices.push(LONG_S_UTF8);
            }
            let Ok(ac) = CompiledAsciiCiMultiNeedle::build(&slices) else {
                return Err(DirectCompileError::LiteralAutomaton);
            };
            ChunkPrefilter::AsciiCaseInsensitive(Box::new(ac))
        }
    } else {
        ChunkPrefilter::None
    };
    Ok(FusedRegexChunk {
        set,
        clauses: Box::from(cids),
        needs_ascii_non_ws: meta.ascii_non_ws,
        needs_digit: meta.needs_digit,
        prefilter,
    })
}

/// Accumulated discriminator entries ready to materialize into a `FusedBucket`.
struct BucketAccumulator<'a> {
    /// Exact byte-slice lookup entries.
    exact_entries: Vec<(Box<[u8]>, ClauseId)>,
    /// Positive regex patterns to group into fused `RegexSet` chunks.
    indexed: Vec<AnalyzedPattern<'a>>,
    /// Positive minimum-byte-length entries (`min_len >= 1`).
    min_len_entries: Vec<(u16, ClauseId)>,
    /// Arbitrary-length negative-prefix entries.
    exclude_prefix_entries: Vec<(Box<[u8]>, ClauseId)>,
    /// Exact 1-based line-number entries.
    exact_line_entries: Vec<(usize, ClauseId)>,
    /// Owner AST-kind entries (`OwnerKindMap`).
    owner_kind_entries: Vec<(KindBits, ClauseId)>,
    /// Kind-discriminated clauses (strictly `BucketScope::KindIndexed`, capped at `MAX_KIND_ONLY_PER_BUCKET`).
    kind_only: Vec<ClauseId>,
}

impl<'a> BucketAccumulator<'a> {
    /// Create an empty discriminator accumulator.
    fn empty() -> Self {
        Self {
            exact_entries: Vec::new(),
            indexed: Vec::new(),
            min_len_entries: Vec::new(),
            exclude_prefix_entries: Vec::new(),
            exact_line_entries: Vec::new(),
            owner_kind_entries: Vec::new(),
            kind_only: Vec::new(),
        }
    }

    /// Record a non-`None` discriminator for `cid`, returning `Flag::Lowered` when `disc` is `None`.
    fn push_discriminator(&mut self, cid: ClauseId, disc: ClauseDiscriminator<'a>) -> Flag {
        match disc {
            ClauseDiscriminator::Exact(words) => {
                self.exact_entries
                    .extend(words.iter().cloned().map(|word| (word, cid)));
                Flag::Raised
            }
            ClauseDiscriminator::BorrowedRegex(pat) => {
                self.indexed.push(analyze_pattern(Cow::Borrowed(pat), cid));
                Flag::Raised
            }
            ClauseDiscriminator::OwnedRegex(pat) => {
                self.indexed.push(analyze_pattern(Cow::Owned(pat), cid));
                Flag::Raised
            }
            ClauseDiscriminator::ExcludePrefix(prefix) => {
                self.exclude_prefix_entries
                    .push((Box::<[u8]>::from(prefix), cid));
                Flag::Raised
            }
            ClauseDiscriminator::MinLen(len) => {
                self.min_len_entries.push((len, cid));
                Flag::Raised
            }
            ClauseDiscriminator::ExactLine(line) => {
                self.exact_line_entries.push((line, cid));
                Flag::Raised
            }
            ClauseDiscriminator::OwnerKinds(mask) => {
                push_owner_kind_mask(mask, cid, &mut self.owner_kind_entries)
            }
            ClauseDiscriminator::None => Flag::Lowered,
        }
    }

    /// Materialize accumulated entries into an indexed `FusedBucket`.
    fn finalize(mut self) -> Result<FusedBucket, DirectCompileError> {
        let exact = ExactClauseMap::from_entries(self.exact_entries);
        let min_len = MinLenIndex::from_entries(self.min_len_entries);
        let exclude_prefixes = ExcludePrefixIndex::from_entries(self.exclude_prefix_entries);
        let exact_line = ExactLineMap::from_entries(self.exact_line_entries);
        let owner_kind = OwnerKindMap::from_entries(self.owner_kind_entries);
        self.kind_only.sort_unstable();
        self.kind_only.dedup();
        if self.kind_only.len() > MAX_KIND_ONLY_PER_BUCKET {
            return Err(DirectCompileError::UnindexableClause);
        }
        let regex_chunks = build_fused_regex_chunks(self.indexed)?;
        Ok(FusedBucket {
            exact,
            regex_chunks,
            min_len,
            exclude_prefixes,
            exact_line,
            owner_kind,
            kind_only: self.kind_only.into_boxed_slice(),
        })
    }
}

/// Active regex-chunk batching buffer used while partitioning analyzed patterns into chunks.
struct ChunkBuilder<'a> {
    /// Patterns accumulated in the current chunk.
    pats: Vec<Cow<'a, str>>,
    /// Parallel clause ordinals for each accumulated pattern.
    cids: Vec<ClauseId>,
    /// Union of required ASCII-CI screening literals for the current chunk.
    lits: BTreeSet<Box<[u8]>>,
    /// Accumulated Unicode case-fold requirements for the current chunk.
    folds: UnicodeFoldFlags,
    /// Total source byte length of accumulated patterns.
    bytes: usize,
    /// Selectivity tier of the current chunk.
    tier: ChunkTier,
    /// Whether every accumulated pattern requires ASCII non-whitespace.
    ascii: Flag,
    /// Whether every accumulated pattern requires a decimal digit.
    digit: Flag,
}

impl<'a> ChunkBuilder<'a> {
    /// Creates an empty chunk builder with initial batch metadata.
    fn empty() -> Self {
        Self {
            pats: Vec::new(),
            cids: Vec::new(),
            lits: BTreeSet::new(),
            folds: UnicodeFoldFlags::lowered(),
            bytes: 0,
            tier: ChunkTier::AsciiLitLong,
            ascii: Flag::Raised,
            digit: Flag::Lowered,
        }
    }

    /// Reports whether `item` requires flushing the current batch before appending.
    fn must_flush_for(&self, item: &AnalyzedPattern<'a>) -> Flag {
        let max_pats = if item.tier == ChunkTier::AsciiLitShort {
            MAX_SHORT_CHUNK_PATTERNS
        } else {
            MAX_CHUNK_PATTERNS
        };
        if !self.pats.is_empty()
            && (self.pats.len() >= max_pats
                || self.bytes + item.pat.len() > MAX_CHUNK_BYTES
                || self.tier != item.tier
                || self.ascii != item.ascii_non_ws
                || self.digit != item.needs_digit
                || self.lits.len() + item.literals.len() > MAX_CHUNK_LITERALS)
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

/// Flushes any accumulated patterns in `cur` into `chunks` and resets the bounded batch buffers.
fn flush_chunk_builder(
    cur: &mut ChunkBuilder<'_>,
    chunks: &mut Vec<FusedRegexChunk>,
) -> Result<(), DirectCompileError> {
    if cur.pats.is_empty() {
        return Ok(());
    }
    let refs: Vec<&str> = cur.pats.iter().map(Cow::as_ref).collect();
    chunks.push(finalize_chunk(
        &refs,
        &cur.cids,
        ChunkMeta {
            tier: cur.tier,
            ascii_non_ws: cur.ascii,
            needs_digit: cur.digit,
            folds: cur.folds,
        },
        cur.lits.iter().map(Box::as_ref),
    )?);
    cur.pats.clear();
    cur.pats.shrink_to(MAX_CHUNK_PATTERNS);
    cur.cids.clear();
    cur.cids.shrink_to(MAX_CHUNK_PATTERNS);
    cur.lits.clear();
    cur.folds = UnicodeFoldFlags::lowered();
    cur.bytes = 0;
    Ok(())
}

/// Groups analyzed regex patterns by selectivity tier and compiles fused `RegexSet` chunks.
fn build_fused_regex_chunks(
    mut indexed: Vec<AnalyzedPattern<'_>>,
) -> Result<Box<[FusedRegexChunk]>, DirectCompileError> {
    indexed.sort_unstable_by_key(|item| {
        (
            item.tier,
            u8::from(item.needs_digit != Flag::Raised),
            u8::from(item.ascii_non_ws != Flag::Raised),
            item.cid,
        )
    });
    let mut chunks: Vec<FusedRegexChunk> = Vec::new();
    let mut cur = ChunkBuilder::empty();
    for item in indexed {
        if item.pat.len() > LARGE_PATTERN_BYTES {
            chunks.push(finalize_chunk(
                &[item.pat.as_ref()],
                &[item.cid],
                ChunkMeta {
                    tier: item.tier,
                    ascii_non_ws: item.ascii_non_ws,
                    needs_digit: item.needs_digit,
                    folds: item.folds,
                },
                item.literals.iter().map(Box::as_ref),
            )?);
            continue;
        }
        if cur.must_flush_for(&item) == Flag::Raised {
            flush_chunk_builder(&mut cur, &mut chunks)?;
        }
        cur.tier = item.tier;
        cur.ascii = item.ascii_non_ws;
        cur.digit = item.needs_digit;
        cur.bytes += item.pat.len();
        cur.pats.push(item.pat);
        cur.cids.push(item.cid);
        cur.folds.merge(item.folds);
        cur.lits.extend(item.literals);
    }
    flush_chunk_builder(&mut cur, &mut chunks)?;
    Ok(chunks.into_boxed_slice())
}

/// Builds a zero-fallback `FusedBucket` indexing every clause natively (rejecting unindexable unkinded clauses).
pub(super) fn build_fused_bucket(
    clauses: &[CompiledClause],
    fast_gates: &[ClauseFastGate],
    cids: &[ClauseId],
    scope: BucketScope,
) -> Result<FusedBucket, DirectCompileError> {
    if cids.is_empty() {
        return Ok(FusedBucket::empty());
    }
    let mut acc = BucketAccumulator::empty();
    for &cid in cids {
        let Some(clause) = clauses.get(cid.0) else {
            continue;
        };
        let gate = fast_gates
            .get(cid.0)
            .copied()
            .unwrap_or_else(ClauseFastGate::empty);
        let disc = extract_clause_discriminator(clause, gate);
        if acc.push_discriminator(cid, disc) == Flag::Lowered {
            match scope {
                BucketScope::KindIndexed => acc.kind_only.push(cid),
                BucketScope::Unkinded => return Err(DirectCompileError::UnindexableClause),
            }
        }
    }
    acc.finalize()
}

/// Builds zero-fallback `line_dispatch`, `line_prev_dispatch`, and `line_next_dispatch` buckets.
pub(super) fn build_line_dispatch(
    clauses: &[CompiledClause],
    fast_gates: &[ClauseFastGate],
    cids: &[ClauseId],
) -> Result<LineDispatchBuckets, DirectCompileError> {
    if cids.is_empty() {
        return Ok(LineDispatchBuckets {
            current: FusedBucket::empty(),
            prev: FusedBucket::empty(),
            next: FusedBucket::empty(),
        });
    }
    let mut current = BucketAccumulator::empty();
    let mut prev = BucketAccumulator::empty();
    let mut next = BucketAccumulator::empty();
    for &cid in cids {
        let Some(clause) = clauses.get(cid.0) else {
            continue;
        };
        let gate = fast_gates
            .get(cid.0)
            .copied()
            .unwrap_or_else(ClauseFastGate::empty);
        let disc = extract_clause_discriminator(clause, gate);
        if current.push_discriminator(cid, disc) == Flag::Raised {
            continue;
        }
        match extract_line_neighbor_discriminator(clause) {
            LineNeighborDiscriminator::Prev(nd) => {
                if prev.push_discriminator(cid, nd) == Flag::Lowered {
                    return Err(DirectCompileError::UnindexableClause);
                }
            }
            LineNeighborDiscriminator::Next(nd) => {
                if next.push_discriminator(cid, nd) == Flag::Lowered {
                    return Err(DirectCompileError::UnindexableClause);
                }
            }
            LineNeighborDiscriminator::None => return Err(DirectCompileError::UnindexableClause),
        }
    }
    Ok(LineDispatchBuckets {
        current: current.finalize()?,
        prev: prev.finalize()?,
        next: next.finalize()?,
    })
}
