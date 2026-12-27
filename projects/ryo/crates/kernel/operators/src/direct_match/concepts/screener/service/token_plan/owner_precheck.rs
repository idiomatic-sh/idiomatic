//! `O(R + T)` owner-kind bucket precheck summaries for `token_plan`.

use super::{ObservedToken, is_line_head};
use crate::direct_match::concepts::screener::types::{
    OwnerBucketPrecheck, PrecheckChunkRange, PrecheckState, ScreenWorkerScratch,
};
use crate::direct_match::concepts::vm_ir::fused::{
    LineNumberQuery, LiveChunkList, OwnerKindQuery, dispatch_fused_bucket,
    resolve_bucket_line_query,
};
use crate::direct_match::concepts::vm_ir::trie::{FusedBucket, FusedRegexChunk};
use crate::direct_match::schema::internal::{
    AdjacentSameKind, FG_HAS_FIRST_BYTE, FG_HAS_MAX_END, TokenRootPresence,
};
use crate::direct_match::schema::{DirectProgram, SourceBytes};
use ryo_language::Flag;

/// Whether a prechecked file token matched at least one candidate AST-owned token-root clause.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TokenHitState {
    /// No candidate clause has matched this token yet.
    Unmatched,
    /// At least one candidate clause matched this token.
    Matched,
}

/// Borrowed per-token precheck context keeping `PrecheckDispatchState::dispatch_bucket` compact.
pub(super) struct PrecheckTokenCtx<'a> {
    /// Streamed token and adjacency metadata currently under precheck.
    pub(super) observed: ObservedToken,
    /// Raw bytes of `observed.tok`.
    pub(super) tbytes: &'a [u8],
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

impl PrecheckDispatchState<'_> {
    /// Dispatch one prechecked file token against a single `FusedBucket` and record surviving clauses.
    pub(super) fn dispatch_bucket(
        &mut self,
        bucket: &FusedBucket,
        ctx: &PrecheckTokenCtx<'_>,
        live_idxs: &[usize],
        line_query: LineNumberQuery,
    ) {
        if let Ok(()) = dispatch_fused_bucket::<()>(
            bucket,
            LiveChunkList::Precomputed(live_idxs),
            ctx.tbytes,
            line_query,
            OwnerKindQuery::None,
            |cid| {
                if self.clause_precheck.get(cid.0) != Some(&PrecheckState::Active) {
                    return Ok(());
                }
                if self.tok_matched == TokenHitState::Matched
                    && self.clause_survived.get(cid.0) == Some(&Flag::Raised)
                {
                    return Ok(());
                }
                let Some(clause) = ctx.program.body.clauses.get(cid.0) else {
                    return Ok(());
                };
                let TokenRootPresence::Token(meta) = &clause.token_root else {
                    return Ok(());
                };
                let Some(&gate) = ctx.program.body.fast_gates.get(cid.0) else {
                    return Ok(());
                };
                if precheck_token_matches(ctx.source, ctx.observed, ctx.tbytes, clause, meta, gate)
                    == Flag::Raised
                {
                    if let Some(slot) = self.clause_survived.get_mut(cid.0) {
                        *slot = Flag::Raised;
                    }
                    self.tok_matched = TokenHitState::Matched;
                }
                Ok(())
            },
        ) {
            // Dispatched into bucket with exact lexical and line-number indices (owner_kind handled in O(R + T)).
        }
    }
}

/// Retained capacity cap for reusable flat precheck chunk-index scratch buffers.
const PRECHECK_CHUNKS_RETAIN_CAP: usize = 256;
/// Retained capacity cap for reusable precheck line-start buffers.
const PRECHECK_LINES_RETAIN_CAP: usize = 8_192;

/// Test whether a candidate precheck token satisfies a token-root clause's fast gate, adjacency, and regexes.
#[inline]
pub(super) fn precheck_token_matches(
    source: SourceBytes<'_>,
    observed: ObservedToken,
    tbytes: &[u8],
    clause: &crate::direct_match::schema::CompiledClause,
    meta: &crate::direct_match::schema::internal::TokenRootMeta,
    gate: crate::direct_match::concepts::vm_ir::schema::ClauseFastGate,
) -> Flag {
    if meta.require_adjacent_same_kind != AdjacentSameKind::None
        && observed.adjacent_same_kind == Flag::Lowered
    {
        return Flag::Lowered;
    }
    if (gate.flags & FG_HAS_MAX_END) != 0 && observed.tok.span.end.0 > gate.max_end {
        return Flag::Lowered;
    }
    if tbytes.len() < usize::from(gate.min_len) {
        return Flag::Lowered;
    }
    if gate.needle_a != 0 {
        let found = if gate.needle_b != 0 {
            memchr::memchr2(gate.needle_a, gate.needle_b, tbytes).is_some()
        } else {
            memchr::memchr(gate.needle_a, tbytes).is_some()
        };
        if !found {
            return Flag::Lowered;
        }
    }
    if (gate.flags & FG_HAS_FIRST_BYTE) != 0
        && let Some(&byte) = tbytes.first()
        && byte < 128
        && super::super::bytes::ascii_mask_contains(&clause.first_byte, byte) == Flag::Lowered
    {
        return Flag::Lowered;
    }
    if meta.require_line_head == Flag::Raised
        && is_line_head(source, observed.tok.span.start) == Flag::Lowered
    {
        return Flag::Lowered;
    }
    if meta.root_matches.iter().all(|regex| {
        super::super::bytes::compiled_regex_matches(regex, SourceBytes(tbytes)) == Flag::Raised
    }) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Test whether any clause in `chunk` is active in `precheck_states`.
#[inline]
fn chunk_has_precheck(chunk: &FusedRegexChunk, precheck_states: &[PrecheckState]) -> Flag {
    for cid in &chunk.clauses {
        if precheck_states.get(cid.0) == Some(&PrecheckState::Active) {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Append live regex chunk indices for `bucket` into `out`.
pub(super) fn append_precheck_live_chunks(
    bucket: &FusedBucket,
    precheck_states: &[PrecheckState],
    out: &mut Vec<usize>,
) {
    for (ci, chunk) in bucket.regex_chunks.iter().enumerate() {
        if chunk_has_precheck(chunk, precheck_states) == Flag::Raised {
            out.push(ci);
        }
    }
}

/// Test whether `bucket.exact_line` contains at least one active precheck clause.
#[inline]
pub(super) fn bucket_has_active_line_exact(
    bucket: &FusedBucket,
    precheck_states: &[PrecheckState],
) -> Flag {
    if bucket.exact_line.is_empty() == Flag::Lowered
        && bucket
            .exact_line
            .clauses()
            .any(|cid| precheck_states.get(cid.0) == Some(&PrecheckState::Active))
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Collect live regex chunk indices for `bucket` into flat `out`, returning `(start, len)`.
pub(super) fn collect_precheck_live_chunks(
    bucket: &FusedBucket,
    precheck_states: &[PrecheckState],
    out: &mut Vec<usize>,
) -> PrecheckChunkRange {
    let start = out.len();
    append_precheck_live_chunks(bucket, precheck_states, out);
    PrecheckChunkRange {
        scanned: Flag::Raised,
        has_active_line_exact: bucket_has_active_line_exact(bucket, precheck_states),
        start: u32::try_from(start).unwrap_or(0),
        len: u16::try_from(out.len().saturating_sub(start)).unwrap_or(0),
    }
}

/// Ensure reusable flat precheck scratch arrays on `scratch` are sized to `kind_buckets` and clean.
pub(super) fn reset_precheck_scratch(scratch: &mut ScreenWorkerScratch, kind_buckets: usize) {
    for &tk in &scratch.precheck_touched_chunks {
        if let Some(entry) = scratch.precheck_kind_range.get_mut(tk) {
            *entry = PrecheckChunkRange::unscanned();
        }
    }
    scratch.precheck_touched_chunks.clear();
    if scratch.precheck_touched_chunks.capacity() > PRECHECK_CHUNKS_RETAIN_CAP {
        scratch
            .precheck_touched_chunks
            .shrink_to(PRECHECK_CHUNKS_RETAIN_CAP);
    }
    for &tk in &scratch.precheck_touched_owners {
        if let Some(entry) = scratch.precheck_owner_by_kind.get_mut(tk) {
            *entry = OwnerBucketPrecheck::empty();
        }
    }
    scratch.precheck_touched_owners.clear();
    if scratch.precheck_touched_owners.capacity() > PRECHECK_CHUNKS_RETAIN_CAP {
        scratch
            .precheck_touched_owners
            .shrink_to(PRECHECK_CHUNKS_RETAIN_CAP);
    }
    scratch.precheck_live_chunks.clear();
    if scratch.precheck_live_chunks.capacity() > PRECHECK_CHUNKS_RETAIN_CAP {
        scratch
            .precheck_live_chunks
            .shrink_to(PRECHECK_CHUNKS_RETAIN_CAP);
    }
    scratch.precheck_live_any_chunks.clear();
    if scratch.precheck_live_any_chunks.capacity() > PRECHECK_CHUNKS_RETAIN_CAP {
        scratch
            .precheck_live_any_chunks
            .shrink_to(PRECHECK_CHUNKS_RETAIN_CAP);
    }
    scratch.precheck_line_starts.clear();
    if scratch.precheck_line_starts.capacity() > PRECHECK_LINES_RETAIN_CAP {
        scratch
            .precheck_line_starts
            .shrink_to(PRECHECK_LINES_RETAIN_CAP);
    }
    if scratch.precheck_kind_range.len() < kind_buckets {
        scratch
            .precheck_kind_range
            .resize(kind_buckets, PrecheckChunkRange::unscanned());
    }
    if scratch.precheck_owner_by_kind.len() < kind_buckets {
        scratch
            .precheck_owner_by_kind
            .resize(kind_buckets, OwnerBucketPrecheck::empty());
    }
}

/// Summarize `bucket.owner_kind` ONCE in `O(R_bucket)` to avoid per-token `Θ(R * T)` scans.
pub(super) fn init_owner_precheck(
    bucket: &FusedBucket,
    program: &DirectProgram,
    precheck_states: &[PrecheckState],
    state: &mut OwnerBucketPrecheck,
) {
    state.initialized = Flag::Raised;
    for cid in bucket.owner_kind.clauses() {
        if precheck_states.get(cid.0) != Some(&PrecheckState::Active) {
            continue;
        }
        let Some(clause) = program.body.clauses.get(cid.0) else {
            continue;
        };
        let TokenRootPresence::Token(meta) = &clause.token_root else {
            continue;
        };
        let Some(&gate) = program.body.fast_gates.get(cid.0) else {
            continue;
        };
        debug_assert!(
            gate.min_len == 0
                && gate.needle_a == 0
                && (gate.flags & FG_HAS_FIRST_BYTE) == 0
                && meta.root_matches.is_empty(),
            "owner_kind bucket must hold only clauses without lexical root discriminators"
        );
        let max_end = if (gate.flags & FG_HAS_MAX_END) != 0 {
            gate.max_end
        } else {
            u32::MAX
        };
        let needs_adj = if meta.require_adjacent_same_kind == AdjacentSameKind::None {
            Flag::Lowered
        } else {
            Flag::Raised
        };
        match (needs_adj, meta.require_line_head) {
            (Flag::Lowered, Flag::Lowered) => {
                if state.has_any == Flag::Lowered || max_end > state.max_any_end {
                    state.max_any_end = max_end;
                }
                state.has_any = Flag::Raised;
            }
            (Flag::Lowered, Flag::Raised) => {
                if state.has_line_head == Flag::Lowered || max_end > state.max_line_head_end {
                    state.max_line_head_end = max_end;
                }
                state.has_line_head = Flag::Raised;
            }
            (Flag::Raised, Flag::Lowered) => {
                if state.has_adj == Flag::Lowered || max_end > state.max_adj_end {
                    state.max_adj_end = max_end;
                }
                state.has_adj = Flag::Raised;
            }
            (Flag::Raised, Flag::Raised) => {
                if state.has_adj_line_head == Flag::Lowered || max_end > state.max_adj_line_head_end
                {
                    state.max_adj_line_head_end = max_end;
                }
                state.has_adj_line_head = Flag::Raised;
            }
        }
    }
}

/// Record one prechecked token against an initialized `OwnerBucketPrecheck` in `O(1)`.
#[inline]
pub(super) fn observe_owner_token(
    source: SourceBytes<'_>,
    observed: ObservedToken,
    state: &mut OwnerBucketPrecheck,
) -> Flag {
    if state.has_any == Flag::Lowered
        && state.has_line_head == Flag::Lowered
        && state.has_adj == Flag::Lowered
        && state.has_adj_line_head == Flag::Lowered
    {
        return Flag::Lowered;
    }
    let tok = observed.tok;
    let is_adj_same_kind = observed.adjacent_same_kind;
    let end = tok.span.end.0;
    if state.seen_any == Flag::Lowered || end < state.min_any_end {
        state.min_any_end = end;
    }
    state.seen_any = Flag::Raised;
    let mut matched = if state.has_any == Flag::Raised && end <= state.max_any_end {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    if is_adj_same_kind == Flag::Raised {
        if state.seen_adj == Flag::Lowered || end < state.min_adj_end {
            state.min_adj_end = end;
        }
        state.seen_adj = Flag::Raised;
        if state.has_adj == Flag::Raised && end <= state.max_adj_end {
            matched = Flag::Raised;
        }
    }
    let need_lh = state.has_line_head == Flag::Raised
        || (is_adj_same_kind == Flag::Raised && state.has_adj_line_head == Flag::Raised);
    if need_lh && is_line_head(source, tok.span.start) == Flag::Raised {
        if state.seen_line_head == Flag::Lowered || end < state.min_line_head_end {
            state.min_line_head_end = end;
        }
        state.seen_line_head = Flag::Raised;
        if state.has_line_head == Flag::Raised && end <= state.max_line_head_end {
            matched = Flag::Raised;
        }
        if is_adj_same_kind == Flag::Raised {
            if state.seen_adj_line_head == Flag::Lowered || end < state.min_adj_line_head_end {
                state.min_adj_line_head_end = end;
            }
            state.seen_adj_line_head = Flag::Raised;
            if state.has_adj_line_head == Flag::Raised && end <= state.max_adj_line_head_end {
                matched = Flag::Raised;
            }
        }
    }
    matched
}

/// Dispatch one prechecked token against its kind-indexed `FusedBucket`, returning whether it matched.
pub(super) fn precheck_kind_bucket(
    tk: usize,
    bucket: &FusedBucket,
    tok_ctx: &PrecheckTokenCtx<'_>,
    scratch: &mut ScreenWorkerScratch,
) -> TokenHitState {
    let range = if let Some(entry) = scratch.precheck_kind_range.get(tk).copied()
        && entry.scanned == Flag::Raised
    {
        entry
    } else {
        let computed = collect_precheck_live_chunks(
            bucket,
            &scratch.tok_clause_precheck,
            &mut scratch.precheck_live_chunks,
        );
        if let Some(slot) = scratch.precheck_kind_range.get_mut(tk) {
            *slot = computed;
            scratch.precheck_touched_chunks.push(tk);
        }
        computed
    };
    let mut tok_matched = TokenHitState::Unmatched;
    if bucket.owner_kind.is_empty() == Flag::Lowered
        && let Some(owner_state) = scratch.precheck_owner_by_kind.get_mut(tk)
    {
        if owner_state.initialized == Flag::Lowered {
            init_owner_precheck(
                bucket,
                tok_ctx.program,
                &scratch.tok_clause_precheck,
                owner_state,
            );
            scratch.precheck_touched_owners.push(tk);
        }
        if observe_owner_token(tok_ctx.source, tok_ctx.observed, owner_state) == Flag::Raised {
            tok_matched = TokenHitState::Matched;
        }
    }
    let lo = usize::try_from(range.start).unwrap_or(0);
    let hi = lo + usize::from(range.len);
    let live_idxs = if range.len == 0 {
        &[][..]
    } else {
        match scratch.precheck_live_chunks.get(lo..hi) {
            Some(slice) => slice,
            None => &[][..],
        }
    };
    let line_query = if range.has_active_line_exact == Flag::Raised {
        resolve_bucket_line_query(
            bucket,
            tok_ctx.source.0,
            tok_ctx.observed.tok.span.start,
            &mut scratch.precheck_line_starts,
        )
    } else {
        LineNumberQuery::None
    };
    let mut dispatch_state = PrecheckDispatchState {
        clause_precheck: &scratch.tok_clause_precheck,
        clause_survived: &mut scratch.tok_clause_survived,
        tok_matched,
    };
    dispatch_state.dispatch_bucket(bucket, tok_ctx, live_idxs, line_query);
    dispatch_state.tok_matched
}

/// Mark surviving owner-kind clauses for one bucket ONCE in `O(R_bucket)` after token streaming.
pub(super) fn mark_surviving_owner_clauses(
    bucket: &FusedBucket,
    program: &DirectProgram,
    state: OwnerBucketPrecheck,
    scratch: &mut ScreenWorkerScratch,
) {
    if state.seen_any == Flag::Lowered {
        return;
    }
    for cid in bucket.owner_kind.clauses() {
        if scratch.tok_clause_precheck.get(cid.0) != Some(&PrecheckState::Active) {
            continue;
        }
        let Some(clause) = program.body.clauses.get(cid.0) else {
            continue;
        };
        let TokenRootPresence::Token(meta) = &clause.token_root else {
            continue;
        };
        let Some(&gate) = program.body.fast_gates.get(cid.0) else {
            continue;
        };
        let max_end = if (gate.flags & FG_HAS_MAX_END) != 0 {
            gate.max_end
        } else {
            u32::MAX
        };
        let needs_adj = if meta.require_adjacent_same_kind == AdjacentSameKind::None {
            Flag::Lowered
        } else {
            Flag::Raised
        };
        let survived = match (needs_adj, meta.require_line_head) {
            (Flag::Lowered, Flag::Lowered) => state.min_any_end <= max_end,
            (Flag::Lowered, Flag::Raised) => {
                state.seen_line_head == Flag::Raised && state.min_line_head_end <= max_end
            }
            (Flag::Raised, Flag::Lowered) => {
                state.seen_adj == Flag::Raised && state.min_adj_end <= max_end
            }
            (Flag::Raised, Flag::Raised) => {
                state.seen_adj_line_head == Flag::Raised && state.min_adj_line_head_end <= max_end
            }
        };
        if survived && let Some(slot) = scratch.tok_clause_survived.get_mut(cid.0) {
            *slot = Flag::Raised;
        }
    }
}
