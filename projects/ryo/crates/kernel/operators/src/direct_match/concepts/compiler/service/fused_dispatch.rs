//! Canonical fused multi-clause `RegexSet` + O(1) exact-map + SIMD `AhoCorasick` pre-dispatch builder.

use super::{fused_dispatch_hir, fused_dispatch_literals, fused_dispatch_patterns, ir_builders};
use crate::direct_match::concepts::compiler_screening::types::{
    AnalyzedPattern, BucketScope, BucketWork, ByteSliceScratch, ChunkMeta, ChunkTier,
    ClauseDiscriminator, ExactClauseEntries, ExactLineEntries, ExcludePrefixEntries, FusedWordBuf,
    LineDispatchBuckets, LineNeighborDiscriminator, MinLenEntries, OwnerKindEntries,
    PatternRefSlice, PatternText,
};
use crate::direct_match::concepts::compiler_shape::types::{CompilerBytes, CompilerStr};
use crate::direct_match::concepts::vm_fused::schema::{
    ChunkPrefilter, FusedBucket, FusedRegexChunk,
};
use crate::direct_match::concepts::vm_ir::schema::{
    CLAUSE_FAST_GATE_EMPTY, ClauseFastGate, ClauseId,
};
use crate::direct_match::concepts::vm_search::schema::{
    BoundedRegexPattern, BoundedRegexPatterns, ByteNeedles, CompiledAsciiCiMultiNeedle,
    CompiledByteRegex, CompiledByteRegexSet,
};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::CompiledClause;
use ryo_language::Flag;
use std::collections::BTreeSet;

/// Compile-time structural upper bound on undiscriminated same-kind token clauses (`kind_only`).
const MAX_KIND_ONLY_PER_BUCKET: usize = 8;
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
/// Maximum compiled byte-regex size budget per fused `RegexSet` chunk.
const REGEX_SIZE_LIMIT: usize = 64 * 1024 * 1024;
/// UTF-8 encoding of U+212A (KELVIN SIGN), which Unicode-folds to ASCII `k`/`K`.
const KELVIN_SIGN_UTF8: [u8; 3] = [0xE2, 0x84, 0xAA];
/// UTF-8 encoding of U+017F (LATIN SMALL LETTER LONG S), which Unicode-folds to ASCII `s`/`S`.
const LONG_S_UTF8: [u8; 2] = [0xC5, 0xBF];

/// Borrows the pattern string slice out of a `PatternText`.
fn pattern_text_as_str<'a>(pat: &'a PatternText<'a>) -> CompilerStr<'a> {
    match pat {
        PatternText::Borrowed(borrowed) => *borrowed,
        PatternText::Owned(owned) => CompilerStr(owned.0.as_str()),
    }
}

/// Inserts every word stored in `buf` into `out` as borrowed `CompilerBytes`s.
fn extend_word_buf_set<'a>(
    mut out: BTreeSet<CompilerBytes<'a>>,
    buf: &'a FusedWordBuf,
) -> BTreeSet<CompilerBytes<'a>> {
    let mut start = 0_usize;
    for &end in &buf.ends {
        if let Some(slice) = buf.data.0.get(start..end.0)
            && !out.insert(CompilerBytes(slice))
        {
            start = end.0;
            continue;
        }
        start = end.0;
    }
    out
}

/// Compiles a single fused `RegexSet` chunk and its optional SIMD Aho-Corasick prefilter.
fn finalize_chunk(
    pats: PatternRefSlice<'_>,
    cids: &[ClauseId],
    meta: ChunkMeta,
    lits: &ByteSliceScratch<'_>,
) -> Result<FusedRegexChunk, DirectCompileError> {
    let Ok(set) = CompiledByteRegexSet::try_from(BoundedRegexPatterns {
        patterns: pats.0,
        size_limit: REGEX_SIZE_LIMIT,
    }) else {
        return Err(DirectCompileError::InvalidRegex);
    };
    let patterns = if pats.0.len() > 1 {
        let Ok(compiled) = pats
            .0
            .iter()
            .map(|pat| {
                CompiledByteRegex::try_from(BoundedRegexPattern {
                    pattern: pat,
                    size_limit: REGEX_SIZE_LIMIT,
                })
            })
            .collect::<Result<Box<[_]>, _>>()
        else {
            return Err(DirectCompileError::InvalidRegex);
        };
        compiled
    } else {
        Box::new([])
    };
    let prefilter = if matches!(
        meta.tier,
        ChunkTier::AsciiLitLong | ChunkTier::AsciiLitShort
    ) && !lits.0.is_empty()
    {
        let Ok(ac) = CompiledAsciiCiMultiNeedle::try_from(ByteNeedles(&lits.0)) else {
            return Err(DirectCompileError::LiteralAutomaton);
        };
        ChunkPrefilter::AsciiCaseInsensitive(Box::new(ac))
    } else {
        ChunkPrefilter::None
    };
    Ok(FusedRegexChunk {
        set,
        patterns,
        clauses: Box::from(cids),
        needs_ascii_non_ws: meta.ascii_non_ws,
        needs_digit: meta.needs_digit,
        prefilter,
    })
}

/// Creates an empty discriminator work buffer.
fn empty_bucket_work<'a>() -> BucketWork<'a> {
    BucketWork {
        exact_entries: ExactClauseEntries(Vec::new()),
        indexed: Vec::new(),
        min_len_entries: MinLenEntries(Vec::new()),
        exclude_prefix_entries: ExcludePrefixEntries(Vec::new()),
        exact_line_entries: ExactLineEntries(Vec::new()),
        owner_kind_entries: OwnerKindEntries(Vec::new()),
        kind_only: Vec::new(),
        last_pushed: Flag::Lowered,
    }
}

/// Records a non-`None` discriminator for `cid`, setting `work.last_pushed`.
fn push_discriminator<'a>(
    mut work: BucketWork<'a>,
    cid: ClauseId,
    disc: ClauseDiscriminator<'a>,
) -> BucketWork<'a> {
    work.last_pushed = match disc {
        ClauseDiscriminator::Exact(words) => {
            work.exact_entries.0.reserve(words.0.len());
            for word in words.0 {
                work.exact_entries
                    .0
                    .push((Box::<[u8]>::from(word.as_ref()), cid));
            }
            Flag::Raised
        }
        ClauseDiscriminator::BorrowedRegex(pat) => {
            work.indexed.push(fused_dispatch_hir::analyze_pattern(
                PatternText::Borrowed(pat),
                cid,
            ));
            Flag::Raised
        }
        ClauseDiscriminator::OwnedRegex(pat) => {
            work.indexed.push(fused_dispatch_hir::analyze_pattern(
                PatternText::Owned(pat),
                cid,
            ));
            Flag::Raised
        }
        ClauseDiscriminator::ExcludePrefix(prefix) => {
            work.exclude_prefix_entries
                .0
                .push((Box::<[u8]>::from(prefix.0), cid));
            Flag::Raised
        }
        ClauseDiscriminator::MinLen(len) => {
            work.min_len_entries.0.push((len.0, cid));
            Flag::Raised
        }
        ClauseDiscriminator::ExactLine(line) => {
            work.exact_line_entries.0.push((line.0, cid));
            Flag::Raised
        }
        ClauseDiscriminator::OwnerKinds(mask) => {
            fused_dispatch_patterns::push_owner_kind_mask(mask, cid, &mut work.owner_kind_entries)
        }
        ClauseDiscriminator::None => Flag::Lowered,
    };
    work
}

/// Appends `buf`'s words plus any required Unicode fold bytes into `scratch`.
fn fill_lit_scratch_from_buf<'a>(
    mut scratch: ByteSliceScratch<'a>,
    buf: &'a FusedWordBuf,
    meta: ChunkMeta,
) -> ByteSliceScratch<'a> {
    scratch.0.clear();
    scratch.0.shrink_to(MAX_CHUNK_LITERALS);
    let mut start = 0_usize;
    for &end in &buf.ends {
        if let Some(slice) = buf.data.0.get(start..end.0) {
            scratch.0.push(slice);
        }
        start = end.0;
    }
    if !scratch.0.is_empty() {
        if meta.folds.kelvin == Flag::Raised {
            scratch.0.push(&KELVIN_SIGN_UTF8);
        }
        if meta.folds.long_s == Flag::Raised {
            scratch.0.push(&LONG_S_UTF8);
        }
    }
    scratch
}

/// Appends `set`'s words plus any required Unicode fold bytes into `scratch`.
fn fill_lit_scratch_from_set<'a>(
    mut scratch: ByteSliceScratch<'a>,
    set: &BTreeSet<CompilerBytes<'a>>,
    meta: ChunkMeta,
) -> ByteSliceScratch<'a> {
    scratch.0.clear();
    scratch.0.shrink_to(MAX_CHUNK_LITERALS);
    for slice in set {
        scratch.0.push(slice.0);
    }
    if !scratch.0.is_empty() {
        if meta.folds.kelvin == Flag::Raised {
            scratch.0.push(&KELVIN_SIGN_UTF8);
        }
        if meta.folds.long_s == Flag::Raised {
            scratch.0.push(&LONG_S_UTF8);
        }
    }
    scratch
}

/// Materializes accumulated discriminator entries into an indexed `FusedBucket`.
fn finalize_bucket_work(mut work: BucketWork<'_>) -> Result<FusedBucket, DirectCompileError> {
    let exact = ir_builders::build_exact_clause_map(work.exact_entries);
    let min_len = ir_builders::build_min_len_index(work.min_len_entries);
    let exclude_prefixes = ir_builders::build_exclude_prefix_index(work.exclude_prefix_entries);
    let exact_line = ir_builders::build_exact_line_map(work.exact_line_entries);
    let owner_kind = ir_builders::build_owner_kind_map(work.owner_kind_entries);
    work.kind_only.sort_unstable();
    work.kind_only.dedup();
    if work.kind_only.len() > MAX_KIND_ONLY_PER_BUCKET {
        return Err(DirectCompileError::UnindexableClause);
    }
    work.indexed.sort_unstable_by_key(|item| {
        (
            item.tier,
            u8::from(item.needs_digit != Flag::Raised),
            u8::from(item.ascii_non_ws != Flag::Raised),
            item.cid,
        )
    });
    let indexed_slice: &[AnalyzedPattern<'_>] = &work.indexed;
    let est_chunks = (indexed_slice.len() / MAX_CHUNK_PATTERNS).saturating_add(1);
    let mut chunks: Vec<FusedRegexChunk> = Vec::with_capacity(est_chunks);
    let mut cur_pats: Vec<&str> = Vec::with_capacity(MAX_CHUNK_PATTERNS);
    let mut cur_cids: Vec<ClauseId> = Vec::with_capacity(MAX_CHUNK_PATTERNS);
    let mut cur_lits: BTreeSet<CompilerBytes<'_>> = BTreeSet::new();
    let mut lit_scratch = ByteSliceScratch(Vec::with_capacity(64));
    let mut cur_meta = ChunkMeta {
        tier: ChunkTier::AsciiLitLong,
        ascii_non_ws: Flag::Raised,
        needs_digit: Flag::Lowered,
        folds: fused_dispatch_literals::lowered_folds(),
    };
    let mut cur_bytes = 0_usize;
    for item in indexed_slice {
        let pat_str = pattern_text_as_str(&item.pat).0;
        if pat_str.len() > LARGE_PATTERN_BYTES {
            let meta = ChunkMeta {
                tier: item.tier,
                ascii_non_ws: item.ascii_non_ws,
                needs_digit: item.needs_digit,
                folds: item.folds,
            };
            lit_scratch = fill_lit_scratch_from_buf(lit_scratch, &item.literals, meta);
            chunks.push(finalize_chunk(
                PatternRefSlice(&[pat_str]),
                &[item.cid],
                meta,
                &lit_scratch,
            )?);
            continue;
        }
        let max_pats = if item.tier == ChunkTier::AsciiLitShort {
            MAX_SHORT_CHUNK_PATTERNS
        } else {
            MAX_CHUNK_PATTERNS
        };
        if !cur_pats.is_empty()
            && (cur_pats.len() >= max_pats
                || cur_bytes + pat_str.len() > MAX_CHUNK_BYTES
                || cur_meta.tier != item.tier
                || cur_meta.ascii_non_ws != item.ascii_non_ws
                || cur_meta.needs_digit != item.needs_digit
                || cur_lits.len() + item.literals.ends.len() > MAX_CHUNK_LITERALS)
        {
            lit_scratch = fill_lit_scratch_from_set(lit_scratch, &cur_lits, cur_meta);
            chunks.push(finalize_chunk(
                PatternRefSlice(&cur_pats),
                &cur_cids,
                cur_meta,
                &lit_scratch,
            )?);
            cur_pats.clear();
            cur_pats.shrink_to(MAX_CHUNK_PATTERNS);
            cur_cids.clear();
            cur_cids.shrink_to(MAX_CHUNK_PATTERNS);
            cur_lits.clear();
            cur_meta.folds = fused_dispatch_literals::lowered_folds();
            cur_bytes = 0;
        }
        cur_meta.tier = item.tier;
        cur_meta.ascii_non_ws = item.ascii_non_ws;
        cur_meta.needs_digit = item.needs_digit;
        cur_bytes += pat_str.len();
        cur_pats.push(pat_str);
        cur_cids.push(item.cid);
        cur_meta.folds = fused_dispatch_literals::merge_folds(cur_meta.folds, item.folds);
        cur_lits = extend_word_buf_set(cur_lits, &item.literals);
    }
    if !cur_pats.is_empty() {
        lit_scratch = fill_lit_scratch_from_set(lit_scratch, &cur_lits, cur_meta);
        chunks.push(finalize_chunk(
            PatternRefSlice(&cur_pats),
            &cur_cids,
            cur_meta,
            &lit_scratch,
        )?);
    }
    Ok(FusedBucket {
        exact,
        regex_chunks: chunks.into_boxed_slice(),
        min_len,
        exclude_prefixes,
        exact_line,
        owner_kind,
        kind_only: work.kind_only.into_boxed_slice(),
    })
}

/// Builds a zero-fallback `FusedBucket` indexing every clause natively (rejecting unindexable unkinded clauses).
pub(super) fn build_fused_bucket(
    clauses: &[CompiledClause],
    fast_gates: &[ClauseFastGate],
    cids: &[ClauseId],
    scope: BucketScope,
) -> Result<FusedBucket, DirectCompileError> {
    if cids.is_empty() {
        return Ok(ir_builders::empty_fused_bucket());
    }
    let mut work = empty_bucket_work();
    for &cid in cids {
        let Some(clause) = clauses.get(cid.0) else {
            continue;
        };
        let gate = match fast_gates.get(cid.0) {
            Some(&gate) => gate,
            None => CLAUSE_FAST_GATE_EMPTY,
        };
        let disc = fused_dispatch_patterns::extract_clause_discriminator(clause, gate);
        work = push_discriminator(work, cid, disc);
        if work.last_pushed == Flag::Lowered {
            match scope {
                BucketScope::KindIndexed => work.kind_only.push(cid),
                BucketScope::Unkinded => return Err(DirectCompileError::UnindexableClause),
            }
        }
    }
    finalize_bucket_work(work)
}

/// Builds zero-fallback `line_dispatch`, `line_prev_dispatch`, and `line_next_dispatch` buckets.
pub(super) fn build_line_dispatch(
    clauses: &[CompiledClause],
    fast_gates: &[ClauseFastGate],
    cids: &[ClauseId],
) -> Result<LineDispatchBuckets, DirectCompileError> {
    if cids.is_empty() {
        return Ok(LineDispatchBuckets {
            current: ir_builders::empty_fused_bucket(),
            prev: ir_builders::empty_fused_bucket(),
            next: ir_builders::empty_fused_bucket(),
        });
    }
    let mut current = empty_bucket_work();
    let mut prev = empty_bucket_work();
    let mut next = empty_bucket_work();
    for &cid in cids {
        let Some(clause) = clauses.get(cid.0) else {
            continue;
        };
        let gate = match fast_gates.get(cid.0) {
            Some(&gate) => gate,
            None => CLAUSE_FAST_GATE_EMPTY,
        };
        let disc = fused_dispatch_patterns::extract_clause_discriminator(clause, gate);
        current = push_discriminator(current, cid, disc);
        if current.last_pushed == Flag::Raised {
            continue;
        }
        match fused_dispatch_patterns::extract_line_neighbor_discriminator(clause) {
            LineNeighborDiscriminator::Prev(nd) => {
                prev = push_discriminator(prev, cid, nd);
                if prev.last_pushed == Flag::Lowered {
                    return Err(DirectCompileError::UnindexableClause);
                }
            }
            LineNeighborDiscriminator::Next(nd) => {
                next = push_discriminator(next, cid, nd);
                if next.last_pushed == Flag::Lowered {
                    return Err(DirectCompileError::UnindexableClause);
                }
            }
            LineNeighborDiscriminator::None => return Err(DirectCompileError::UnindexableClause),
        }
    }
    Ok(LineDispatchBuckets {
        current: finalize_bucket_work(current)?,
        prev: finalize_bucket_work(prev)?,
        next: finalize_bucket_work(next)?,
    })
}
