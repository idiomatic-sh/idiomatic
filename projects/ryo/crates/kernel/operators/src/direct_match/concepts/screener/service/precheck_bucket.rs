//! Private `FusedBucket` lookup and zero-closure precheck dispatch helpers for `screener`.

use super::super::types::{PrecheckDispatchState, PrecheckSliceClasses, PrecheckTokenCtx};
use crate::direct_match::concepts::vm_fused::schema::{
    ChunkPrefilter, ExactClauseMap, ExactLineKey, ExcludeGroupSlot, ExcludePrefixIndex,
    FusedBucket, FusedRegexChunk, LineNumberQuery, LiveChunkList, MinLenIndex, PrefixByte,
};
use crate::direct_match::concepts::vm_ir::schema::{ClauseId, SourceBytes};
use ryo_language::{Count, Flag, Offset};

/// Report whether `bucket` contains zero indexed clauses.
#[inline]
pub(super) fn bucket_is_empty(bucket: &FusedBucket) -> Flag {
    if bucket.exact.map.is_empty()
        && bucket.regex_chunks.is_empty()
        && bucket.min_len.entries.is_empty()
        && bucket.exclude_prefixes.entries.is_empty()
        && bucket.exact_line.map.is_empty()
        && bucket.owner_kind.map.is_empty()
        && bucket.kind_only.is_empty()
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Lazily populate physical line-start byte offsets and resolve the 1-based line of `start`
/// only when `bucket.exact_line` is non-empty.
#[inline]
pub(super) fn resolve_bucket_line_query(
    bucket: &FusedBucket,
    source: SourceBytes<'_>,
    start: Offset,
    line_starts: &mut Vec<Count>,
) -> LineNumberQuery {
    if bucket.exact_line.map.is_empty() {
        return LineNumberQuery::None;
    }
    if line_starts.is_empty() {
        line_starts.push(Count(0));
        let mut next_allowed = 0_usize;
        for pos in memchr::memchr2_iter(b'\n', b'\r', source.0) {
            if pos < next_allowed {
                continue;
            }
            next_allowed =
                if source.0.get(pos) == Some(&b'\r') && source.0.get(pos + 1) == Some(&b'\n') {
                    pos + 2
                } else {
                    pos + 1
                };
            line_starts.push(Count(next_allowed));
        }
    }
    let lo = match usize::try_from(start.0) {
        Ok(val) => val,
        Err(_) => usize::MAX,
    };
    let line = line_starts.partition_point(|entry| entry.0 <= lo);
    LineNumberQuery::OneBased(line)
}

/// Look up exact byte-slice matches inside `exact` with length and ASCII edge-byte pre-filters.
#[inline]
fn exact_lookup<'a>(exact: &'a ExactClauseMap, src: SourceBytes<'_>) -> &'a [ClauseId] {
    if exact.map.is_empty() {
        return &[];
    }
    let bytes = src.0;
    let len = bytes.len();
    if len < exact.min_len || len > exact.max_len {
        return &[];
    }
    if len < 64 && (exact.len_mask & (1_u64 << len)) == 0 {
        return &[];
    }
    if let Some(&first) = bytes.first()
        && first < 128_u8
        && exact
            .first_byte
            .get(usize::from(first >> 6_u32))
            .is_some_and(|&word| (word & (1_u64 << (first & 63_u8))) == 0)
    {
        return &[];
    }
    if let Some(&last) = bytes.last()
        && last < 128_u8
        && exact
            .last_byte
            .get(usize::from(last >> 6_u32))
            .is_some_and(|&word| (word & (1_u64 << (last & 63_u8))) == 0)
    {
        return &[];
    }
    match exact.map.get(bytes) {
        Some(clauses) => clauses,
        None => &[],
    }
}

/// Scan `src` once for ASCII non-whitespace and digit lead bytes.
#[inline]
fn classify_slice_bytes(src: SourceBytes<'_>) -> PrecheckSliceClasses {
    let mut has_ascii_non_ws = Flag::Lowered;
    let mut has_digit = Flag::Lowered;
    for &byte in src.0 {
        if byte < 128 {
            if !matches!(byte, b' ' | b'\t' | b'\n' | b'\r') {
                has_ascii_non_ws = Flag::Raised;
                if byte.is_ascii_digit() {
                    has_digit = Flag::Raised;
                    break;
                }
            }
        } else if matches!(byte, 0xD9 | 0xDB | 0xDF | 0xE0 | 0xE1 | 0xEA | 0xEF | 0xF0) {
            has_digit = Flag::Raised;
        } else {
            // Other non-ASCII bytes do not affect digit or ASCII checks.
        }
    }
    PrecheckSliceClasses {
        has_ascii_non_ws,
        has_digit,
    }
}

impl PrecheckDispatchState<'_> {
    /// Record every `min_len` clause satisfied by `ctx.tbytes`.
    #[inline]
    fn dispatch_min_len(&mut self, index: &MinLenIndex, ctx: &PrecheckTokenCtx<'_>) {
        if index.entries.is_empty() {
            return;
        }
        let cap = match u16::try_from(ctx.tbytes.0.len()) {
            Ok(val) => val,
            Err(_) => u16::MAX,
        };
        let end = index
            .entries
            .partition_point(|&(min_len, _)| min_len <= cap);
        if let Some(matched) = index.entries.get(..end) {
            for &(_, cid) in matched {
                self.record_precheck_candidate(cid, ctx);
            }
        }
    }

    /// Evaluate one `FusedRegexChunk` against `ctx.tbytes` and record surviving precheck clauses.
    #[inline]
    fn dispatch_regex_chunk(
        &mut self,
        chunk: &FusedRegexChunk,
        ctx: &PrecheckTokenCtx<'_>,
        classes: PrecheckSliceClasses,
    ) {
        let bytes = ctx.tbytes.0;
        if chunk.needs_ascii_non_ws == Flag::Raised && classes.has_ascii_non_ws == Flag::Lowered {
            return;
        }
        if chunk.needs_digit == Flag::Raised && classes.has_digit == Flag::Lowered {
            return;
        }
        if let ChunkPrefilter::AsciiCaseInsensitive(automaton) = &chunk.prefilter
            && !automaton.0.is_match(bytes)
        {
            return;
        }
        if !chunk.set.0.is_match(bytes) {
            return;
        }
        if let [only_cid] = chunk.clauses.as_ref() {
            self.record_precheck_candidate(*only_cid, ctx);
            return;
        }
        for (regex, &cid) in chunk.patterns.iter().zip(chunk.clauses.iter()) {
            if regex.0.is_match(bytes) {
                self.record_precheck_candidate(cid, ctx);
            }
        }
    }

    /// Record every clause in `index` whose excluded prefix does not match `ctx.tbytes`.
    #[inline]
    fn dispatch_exclude_prefixes(
        &mut self,
        index: &ExcludePrefixIndex,
        ctx: &PrecheckTokenCtx<'_>,
    ) {
        if index.entries.is_empty() {
            return;
        }
        let mut matched_lo = 0_u64;
        let hi_cap = if index.entries.len() >= 64 {
            index.entries.len().min(ctx.tbytes.0.len())
        } else {
            0
        };
        let mut matched_hi: Vec<u32> = Vec::with_capacity(hi_cap);
        let mut cur = 0_usize;
        for &byte in ctx.tbytes.0 {
            let Some(node) = index.nodes.get(cur) else {
                break;
            };
            let next = if node.edges.len() <= 8 {
                node.edges
                    .iter()
                    .find_map(|edge| (edge.byte.0 == byte).then_some(edge.target.0))
            } else {
                match node
                    .edges
                    .binary_search_by_key(&PrefixByte(byte), |edge| edge.byte)
                {
                    Ok(pos) => node.edges.get(pos).map(|edge| edge.target.0),
                    Err(_) => None,
                }
            };
            let Some(target) = next else {
                break;
            };
            let Ok(next_cur) = usize::try_from(target) else {
                break;
            };
            cur = next_cur;
            if let Some(next_node) = index.nodes.get(cur)
                && let ExcludeGroupSlot::Group(group_id) = next_node.group
            {
                if group_id.0 < 64 {
                    matched_lo |= 1_u64 << group_id.0;
                } else {
                    matched_hi.push(group_id.0);
                }
            }
        }
        if matched_hi.len() > 1 {
            matched_hi.sort_unstable();
        }
        for entry in &index.entries {
            let gid = entry.group.0;
            let excluded = if gid < 64 {
                (matched_lo & (1_u64 << gid)) != 0
            } else {
                matched_hi.binary_search(&gid).is_ok()
            };
            if !excluded {
                self.record_precheck_candidate(entry.clause, ctx);
            }
        }
    }

    /// Dispatch one prechecked file token against a single `FusedBucket` (excluding `owner_kind`, handled in O(R + T)).
    pub(super) fn dispatch_bucket(
        &mut self,
        bucket: &FusedBucket,
        ctx: &PrecheckTokenCtx<'_>,
        live_chunks: LiveChunkList<'_>,
        line_query: LineNumberQuery,
    ) {
        for &cid in exact_lookup(&bucket.exact, ctx.tbytes) {
            self.record_precheck_candidate(cid, ctx);
        }
        if !bucket.regex_chunks.is_empty() {
            match live_chunks {
                LiveChunkList::Precomputed(idxs) => {
                    if !idxs.is_empty() {
                        let classes = classify_slice_bytes(ctx.tbytes);
                        for &ci in idxs {
                            if let Some(chunk) = bucket.regex_chunks.get(ci) {
                                self.dispatch_regex_chunk(chunk, ctx, classes);
                            }
                        }
                    }
                }
                LiveChunkList::All => {
                    let classes = classify_slice_bytes(ctx.tbytes);
                    for chunk in &bucket.regex_chunks {
                        self.dispatch_regex_chunk(chunk, ctx, classes);
                    }
                }
            }
        }
        self.dispatch_min_len(&bucket.min_len, ctx);
        self.dispatch_exclude_prefixes(&bucket.exclude_prefixes, ctx);
        if let LineNumberQuery::OneBased(line) = line_query
            && let Some(cids) = bucket.exact_line.map.get(&ExactLineKey(line))
        {
            for &cid in cids {
                self.record_precheck_candidate(cid, ctx);
            }
        }
        for &cid in &bucket.kind_only {
            self.record_precheck_candidate(cid, ctx);
        }
    }
}
