//! `O(R + T)` owner-kind bucket precheck summaries for `token_plan`.

use super::{ObservedToken, is_line_head};
use crate::direct_match::concepts::screener::types::{
    OwnerBucketPrecheck, PrecheckChunkRange, PrecheckState, ScreenWorkerScratch,
};
use crate::direct_match::concepts::vm_ir::trie::FusedBucket;
use crate::direct_match::schema::internal::{FG_HAS_FIRST_BYTE, FG_HAS_MAX_END, TokenRootPresence};
use crate::direct_match::schema::{DirectProgram, SourceBytes};
use ryo_language::Flag;

/// Retained capacity cap for reusable flat precheck chunk-index scratch buffers.
const PRECHECK_CHUNKS_RETAIN_CAP: usize = 256;
/// Retained capacity cap for reusable precheck line-start buffers.
const PRECHECK_LINES_RETAIN_CAP: usize = 512;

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
        match (meta.require_adjacent_same_kind, meta.require_line_head) {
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
        let survived = match (meta.require_adjacent_same_kind, meta.require_line_head) {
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
