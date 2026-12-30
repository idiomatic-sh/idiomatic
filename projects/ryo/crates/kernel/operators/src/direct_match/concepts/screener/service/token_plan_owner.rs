//! `O(R + T)` owner-kind bucket precheck summaries for `token_plan`.

use super::super::types::{
    AsciiMaskPair, ByteNeedle, KindBucketCount, MaxEndOffset, ObservedToken, OwnerBucketPrecheck,
    PrecheckChunkRange, PrecheckDispatchState, PrecheckPoolLen, PrecheckPoolStart, PrecheckState,
    PrecheckTokenCtx, ScreenWorkerScratch, TokenHitState, TokenKindIndex,
};
use super::precheck_bucket;
use crate::direct_match::concepts::program_ir::constants::{FG_HAS_FIRST_BYTE, FG_HAS_MAX_END};
use crate::direct_match::concepts::program_ir::schema::{
    AdjacentSameKind, TokenRootMeta, TokenRootPresence,
};
use crate::direct_match::concepts::vm_fused::schema::{
    FusedBucket, FusedRegexChunk, LineNumberQuery, LiveChunkList,
};
use crate::direct_match::concepts::vm_ir::schema::{ClauseFastGate, ClauseId, SourceBytes};
use crate::direct_match::schema::{CompiledClause, DirectProgram};
use ryo_language::{Flag, Offset};

/// Retained capacity cap for reusable flat precheck chunk-index scratch buffers.
const PRECHECK_CHUNKS_RETAIN_CAP: usize = 256;
/// Retained capacity cap for reusable precheck line-start buffers.
const PRECHECK_LINES_RETAIN_CAP: usize = 8_192;
/// ASCII upper exclusive bound (`128`).
const ASCII_LIMIT: u8 = 128;
/// Form-feed whitespace byte allowed before a line-head token.
const FORM_FEED_BYTE: u8 = 0x0c;

/// Construct an unscanned empty chunk range.
const fn unscanned_chunk_range() -> PrecheckChunkRange {
    PrecheckChunkRange {
        scanned: Flag::Lowered,
        has_active_line_exact: Flag::Lowered,
        start: PrecheckPoolStart(0),
        len: PrecheckPoolLen(0),
    }
}

/// Construct an uninitialized empty owner-bucket precheck state.
const fn empty_owner_precheck() -> OwnerBucketPrecheck {
    OwnerBucketPrecheck {
        initialized: Flag::Lowered,
        has_any: Flag::Lowered,
        max_any_end: MaxEndOffset(0),
        has_line_head: Flag::Lowered,
        max_line_head_end: MaxEndOffset(0),
        has_adj: Flag::Lowered,
        max_adj_end: MaxEndOffset(0),
        has_adj_line_head: Flag::Lowered,
        max_adj_line_head_end: MaxEndOffset(0),
        seen_any: Flag::Lowered,
        min_any_end: MaxEndOffset(u32::MAX),
        seen_line_head: Flag::Lowered,
        min_line_head_end: MaxEndOffset(u32::MAX),
        seen_adj: Flag::Lowered,
        min_adj_end: MaxEndOffset(u32::MAX),
        seen_adj_line_head: Flag::Lowered,
        min_adj_line_head_end: MaxEndOffset(u32::MAX),
    }
}

/// Test whether `start` is preceded only by horizontal whitespace back to the start of its line.
#[inline]
fn is_line_head(source: SourceBytes<'_>, start: Offset) -> Flag {
    let Ok(idx) = usize::try_from(start.0) else {
        return Flag::Raised;
    };
    let Some(prefix) = source.0.get(..idx) else {
        return Flag::Raised;
    };
    for &byte in prefix.iter().rev() {
        if byte == b'\n' || byte == b'\r' {
            return Flag::Raised;
        }
        if byte != b' ' && byte != b'\t' && byte != FORM_FEED_BYTE {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Test whether a candidate precheck token satisfies a token-root clause's fast gate, adjacency, and regexes.
#[inline]
fn precheck_token_matches(
    ctx: &PrecheckTokenCtx<'_>,
    clause: &CompiledClause,
    meta: &TokenRootMeta,
    gate: ClauseFastGate,
) -> Flag {
    let source = ctx.source;
    let observed = ctx.observed;
    let tbytes = ctx.tbytes;
    if meta.require_adjacent_same_kind != AdjacentSameKind::None
        && observed.adjacent_same_kind == Flag::Lowered
    {
        return Flag::Lowered;
    }
    if (gate.flags & FG_HAS_MAX_END) != 0 && observed.tok.span.end.0 > gate.max_end {
        return Flag::Lowered;
    }
    if tbytes.0.len() < usize::from(gate.min_len) {
        return Flag::Lowered;
    }
    if gate.needle_a != 0 {
        let found = if gate.needle_b != 0 {
            memchr::memchr2(gate.needle_a, gate.needle_b, tbytes.0).is_some()
        } else {
            memchr::memchr(gate.needle_a, tbytes.0).is_some()
        };
        if !found {
            return Flag::Lowered;
        }
    }
    if (gate.flags & FG_HAS_FIRST_BYTE) != 0
        && let Some(&byte) = tbytes.0.first()
        && byte < ASCII_LIMIT
        && AsciiMaskPair(clause.first_byte).contains_byte(ByteNeedle(byte)) == Flag::Lowered
    {
        return Flag::Lowered;
    }
    if meta.require_line_head == Flag::Raised
        && is_line_head(source, observed.tok.span.start) == Flag::Lowered
    {
        return Flag::Lowered;
    }
    if meta
        .root_matches
        .iter()
        .all(|regex| ctx.compiled_regex_matches(regex) == Flag::Raised)
    {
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

impl PrecheckDispatchState<'_> {
    /// Evaluate one candidate clause produced by a `FusedBucket` index and mark survival on match.
    #[inline]
    pub(super) fn record_precheck_candidate(&mut self, cid: ClauseId, ctx: &PrecheckTokenCtx<'_>) {
        if self.clause_precheck.get(cid.0) != Some(&PrecheckState::Active) {
            return;
        }
        if self.tok_matched == TokenHitState::Matched
            && self.clause_survived.get(cid.0) == Some(&Flag::Raised)
        {
            return;
        }
        let Some(clause) = ctx.program.body.clauses.get(cid.0) else {
            return;
        };
        let TokenRootPresence::Token(meta) = &clause.token_root else {
            return;
        };
        let Some(&gate) = ctx.program.body.fast_gates.get(cid.0) else {
            return;
        };
        if precheck_token_matches(ctx, clause, meta, gate) == Flag::Raised {
            if let Some(slot) = self.clause_survived.get_mut(cid.0) {
                *slot = Flag::Raised;
            }
            self.tok_matched = TokenHitState::Matched;
        }
    }
}

impl OwnerBucketPrecheck {
    /// Summarize `bucket.owner_kind` ONCE in `O(R_bucket)` to avoid per-token `Θ(R * T)` scans.
    pub(super) fn init_from_bucket(
        &mut self,
        bucket: &FusedBucket,
        program: &DirectProgram,
        precheck_states: &[PrecheckState],
    ) {
        self.initialized = Flag::Raised;
        for &cid in &bucket.owner_kind.unique_clauses {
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
            let max_end = MaxEndOffset(if (gate.flags & FG_HAS_MAX_END) != 0 {
                gate.max_end
            } else {
                u32::MAX
            });
            let needs_adj = if meta.require_adjacent_same_kind == AdjacentSameKind::None {
                Flag::Lowered
            } else {
                Flag::Raised
            };
            match (needs_adj, meta.require_line_head) {
                (Flag::Lowered, Flag::Lowered) => {
                    if self.has_any == Flag::Lowered || max_end > self.max_any_end {
                        self.max_any_end = max_end;
                    }
                    self.has_any = Flag::Raised;
                }
                (Flag::Lowered, Flag::Raised) => {
                    if self.has_line_head == Flag::Lowered || max_end > self.max_line_head_end {
                        self.max_line_head_end = max_end;
                    }
                    self.has_line_head = Flag::Raised;
                }
                (Flag::Raised, Flag::Lowered) => {
                    if self.has_adj == Flag::Lowered || max_end > self.max_adj_end {
                        self.max_adj_end = max_end;
                    }
                    self.has_adj = Flag::Raised;
                }
                (Flag::Raised, Flag::Raised) => {
                    if self.has_adj_line_head == Flag::Lowered
                        || max_end > self.max_adj_line_head_end
                    {
                        self.max_adj_line_head_end = max_end;
                    }
                    self.has_adj_line_head = Flag::Raised;
                }
            }
        }
    }

    /// Record one prechecked token against this initialized `OwnerBucketPrecheck` in `O(1)`.
    #[inline]
    pub(super) fn observe_token(
        &mut self,
        source: SourceBytes<'_>,
        observed: ObservedToken,
    ) -> Flag {
        if self.has_any == Flag::Lowered
            && self.has_line_head == Flag::Lowered
            && self.has_adj == Flag::Lowered
            && self.has_adj_line_head == Flag::Lowered
        {
            return Flag::Lowered;
        }
        let tok = observed.tok;
        let is_adj_same_kind = observed.adjacent_same_kind;
        let end = MaxEndOffset(tok.span.end.0);
        if self.seen_any == Flag::Lowered || end < self.min_any_end {
            self.min_any_end = end;
        }
        self.seen_any = Flag::Raised;
        let mut matched = if self.has_any == Flag::Raised && end <= self.max_any_end {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        if is_adj_same_kind == Flag::Raised {
            if self.seen_adj == Flag::Lowered || end < self.min_adj_end {
                self.min_adj_end = end;
            }
            self.seen_adj = Flag::Raised;
            if self.has_adj == Flag::Raised && end <= self.max_adj_end {
                matched = Flag::Raised;
            }
        }
        let need_lh = self.has_line_head == Flag::Raised
            || (is_adj_same_kind == Flag::Raised && self.has_adj_line_head == Flag::Raised);
        if need_lh && is_line_head(source, tok.span.start) == Flag::Raised {
            if self.seen_line_head == Flag::Lowered || end < self.min_line_head_end {
                self.min_line_head_end = end;
            }
            self.seen_line_head = Flag::Raised;
            if self.has_line_head == Flag::Raised && end <= self.max_line_head_end {
                matched = Flag::Raised;
            }
            if is_adj_same_kind == Flag::Raised {
                if self.seen_adj_line_head == Flag::Lowered || end < self.min_adj_line_head_end {
                    self.min_adj_line_head_end = end;
                }
                self.seen_adj_line_head = Flag::Raised;
                if self.has_adj_line_head == Flag::Raised && end <= self.max_adj_line_head_end {
                    matched = Flag::Raised;
                }
            }
        }
        matched
    }
}

impl ScreenWorkerScratch {
    /// Test whether `bucket.exact_line` contains at least one active precheck clause.
    #[inline]
    pub(super) fn bucket_has_active_line_exact(&self, bucket: &FusedBucket) -> Flag {
        if !bucket.exact_line.map.is_empty()
            && bucket
                .exact_line
                .unique_clauses
                .iter()
                .any(|cid| self.tok_clause_precheck.get(cid.0) == Some(&PrecheckState::Active))
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Append live regex chunk indices for the wildcard bucket into `self.precheck_live_any_chunks`.
    pub(super) fn append_precheck_live_any_chunks(&mut self, bucket: &FusedBucket) {
        for (ci, chunk) in bucket.regex_chunks.iter().enumerate() {
            if chunk_has_precheck(chunk, &self.tok_clause_precheck) == Flag::Raised {
                self.precheck_live_any_chunks.push(ci);
            }
        }
    }

    /// Collect live regex chunk indices for `bucket` into `self.precheck_live_chunks`.
    fn collect_precheck_live_chunks(&mut self, bucket: &FusedBucket) -> PrecheckChunkRange {
        let start = self.precheck_live_chunks.len();
        for (ci, chunk) in bucket.regex_chunks.iter().enumerate() {
            if chunk_has_precheck(chunk, &self.tok_clause_precheck) == Flag::Raised {
                self.precheck_live_chunks.push(ci);
            }
        }
        let len_usize = self.precheck_live_chunks.len().saturating_sub(start);
        let (Ok(start_u32), Ok(len_u16)) = (u32::try_from(start), u16::try_from(len_usize)) else {
            return unscanned_chunk_range();
        };
        PrecheckChunkRange {
            scanned: Flag::Raised,
            has_active_line_exact: self.bucket_has_active_line_exact(bucket),
            start: PrecheckPoolStart(start_u32),
            len: PrecheckPoolLen(len_u16),
        }
    }

    /// Ensure reusable flat precheck scratch arrays on `self` are sized to `kind_buckets` and clean.
    pub(super) fn reset_precheck_scratch(&mut self, kind_buckets: KindBucketCount) {
        for &tk in &self.precheck_touched_chunks {
            if let Some(entry) = self.precheck_kind_range.get_mut(tk.0) {
                *entry = unscanned_chunk_range();
            }
        }
        self.precheck_touched_chunks.clear();
        if self.precheck_touched_chunks.capacity() > PRECHECK_CHUNKS_RETAIN_CAP {
            self.precheck_touched_chunks
                .shrink_to(PRECHECK_CHUNKS_RETAIN_CAP);
        }
        for &tk in &self.precheck_touched_owners {
            if let Some(entry) = self.precheck_owner_by_kind.get_mut(tk.0) {
                *entry = empty_owner_precheck();
            }
        }
        self.precheck_touched_owners.clear();
        if self.precheck_touched_owners.capacity() > PRECHECK_CHUNKS_RETAIN_CAP {
            self.precheck_touched_owners
                .shrink_to(PRECHECK_CHUNKS_RETAIN_CAP);
        }
        self.precheck_live_chunks.clear();
        if self.precheck_live_chunks.capacity() > PRECHECK_CHUNKS_RETAIN_CAP {
            self.precheck_live_chunks
                .shrink_to(PRECHECK_CHUNKS_RETAIN_CAP);
        }
        self.precheck_live_any_chunks.clear();
        if self.precheck_live_any_chunks.capacity() > PRECHECK_CHUNKS_RETAIN_CAP {
            self.precheck_live_any_chunks
                .shrink_to(PRECHECK_CHUNKS_RETAIN_CAP);
        }
        self.precheck_line_starts.clear();
        if self.precheck_line_starts.capacity() > PRECHECK_LINES_RETAIN_CAP {
            self.precheck_line_starts
                .shrink_to(PRECHECK_LINES_RETAIN_CAP);
        }
        if self.precheck_kind_range.len() < kind_buckets.0 {
            self.precheck_kind_range
                .resize(kind_buckets.0, unscanned_chunk_range());
        }
        if self.precheck_owner_by_kind.len() < kind_buckets.0 {
            self.precheck_owner_by_kind
                .resize(kind_buckets.0, empty_owner_precheck());
        }
    }

    /// Dispatch one prechecked token against its kind-indexed `FusedBucket`, returning whether it matched.
    pub(super) fn precheck_kind_bucket(
        &mut self,
        tk: TokenKindIndex,
        bucket: &FusedBucket,
        tok_ctx: &PrecheckTokenCtx<'_>,
    ) -> TokenHitState {
        let range = if let Some(entry) = self.precheck_kind_range.get(tk.0).copied()
            && entry.scanned == Flag::Raised
        {
            entry
        } else {
            let computed = self.collect_precheck_live_chunks(bucket);
            if let Some(slot) = self.precheck_kind_range.get_mut(tk.0) {
                *slot = computed;
                self.precheck_touched_chunks.push(tk);
            }
            computed
        };
        let mut tok_matched = TokenHitState::Unmatched;
        if !bucket.owner_kind.map.is_empty()
            && let Some(owner_state) = self.precheck_owner_by_kind.get_mut(tk.0)
        {
            if owner_state.initialized == Flag::Lowered {
                owner_state.init_from_bucket(bucket, tok_ctx.program, &self.tok_clause_precheck);
                self.precheck_touched_owners.push(tk);
            }
            if owner_state.observe_token(tok_ctx.source, tok_ctx.observed) == Flag::Raised {
                tok_matched = TokenHitState::Matched;
            }
        }
        let live_idxs = if range.len.0 == 0 {
            &[][..]
        } else if let Ok(lo) = usize::try_from(range.start.0)
            && let Some(slice) = self
                .precheck_live_chunks
                .get(lo..lo + usize::from(range.len.0))
        {
            slice
        } else {
            &[][..]
        };
        let line_query = if range.has_active_line_exact == Flag::Raised {
            precheck_bucket::resolve_bucket_line_query(
                bucket,
                tok_ctx.source,
                tok_ctx.observed.tok.span.start,
                &mut self.precheck_line_starts,
            )
        } else {
            LineNumberQuery::None
        };
        let mut dispatch_state = PrecheckDispatchState {
            clause_precheck: &self.tok_clause_precheck,
            clause_survived: &mut self.tok_clause_survived,
            tok_matched,
        };
        dispatch_state.dispatch_bucket(
            bucket,
            tok_ctx,
            LiveChunkList::Precomputed(live_idxs),
            line_query,
        );
        dispatch_state.tok_matched
    }

    /// Mark surviving owner-kind clauses for one bucket ONCE in `O(R_bucket)` after token streaming.
    pub(super) fn mark_surviving_owner_clauses(
        &mut self,
        bucket: &FusedBucket,
        program: &DirectProgram,
        state: OwnerBucketPrecheck,
    ) {
        if state.seen_any == Flag::Lowered {
            return;
        }
        for &cid in &bucket.owner_kind.unique_clauses {
            if self.tok_clause_precheck.get(cid.0) != Some(&PrecheckState::Active) {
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
            let max_end = MaxEndOffset(if (gate.flags & FG_HAS_MAX_END) != 0 {
                gate.max_end
            } else {
                u32::MAX
            });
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
                    state.seen_adj_line_head == Flag::Raised
                        && state.min_adj_line_head_end <= max_end
                }
            };
            if survived && let Some(slot) = self.tok_clause_survived.get_mut(cid.0) {
                *slot = Flag::Raised;
            }
        }
    }
}
