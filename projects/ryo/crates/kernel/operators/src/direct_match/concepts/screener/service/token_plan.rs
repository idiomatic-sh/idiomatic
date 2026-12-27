//! Per-file indexed token-root scan plan construction for `ScreenerService` (zero `clauses x tokens` scan).

mod owner_precheck;

use self::owner_precheck::{
    init_owner_precheck, mark_surviving_owner_clauses, observe_owner_token, reset_precheck_scratch,
};
use super::bytes;
use crate::direct_match::concepts::screener::types::{
    OwnerBucketPrecheck, PrecheckChunkRange, PrecheckState, ScreenWorkerScratch, TokenRootPlan,
};
use crate::direct_match::concepts::vm_ir::fused::{
    LiveChunkList, OwnerKindQuery, dispatch_fused_bucket, resolve_bucket_line_query,
};
use crate::direct_match::concepts::vm_ir::schema::ClauseFastGate;
use crate::direct_match::concepts::vm_ir::trie::{FusedBucket, FusedRegexChunk};
use crate::direct_match::schema::internal::{
    FG_HAS_FIRST_BYTE, FG_HAS_MAX_END, TokenRootMeta, TokenRootPresence,
};
use crate::direct_match::schema::{ClauseId, CompiledClause, DirectProgram, SourceBytes};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{
    KindMask, MaskAvailability, SyntaxToken, TokenKindMasks, TokenSelection, TokenSignificance,
};
use ryo_language::{Flag, KindBits, Offset};

/// Whether a prechecked file token matched at least one candidate AST-owned token-root clause.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TokenHitState {
    /// No candidate clause has matched this token yet.
    Unmatched,
    /// At least one candidate clause matched this token.
    Matched,
}

/// Optional previous token kind tracked across `file_tokens(TokenSelection::All)` for adjacency filtering.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PrevTokenKind {
    /// No preceding token has been observed yet.
    None,
    /// Preceding token had this kind.
    Kind(KindBits),
}

/// One streamed file token annotated with whether it is immediately preceded by a same-kind token.
#[derive(Clone, Copy)]
pub(super) struct ObservedToken {
    /// Streamed token metadata.
    pub(super) tok: SyntaxToken,
    /// Raised when `tok` is immediately preceded by a same-kind token (or significant token).
    pub(super) adjacent_same_kind: Flag,
}

/// Test whether `start` is preceded only by horizontal whitespace back to the start of its line.
#[inline]
pub(super) fn is_line_head(source: SourceBytes<'_>, start: Offset) -> Flag {
    let idx = usize::try_from(start.0).unwrap_or(0);
    for &byte in source.0.get(..idx).unwrap_or_default().iter().rev() {
        if byte == b'\n' || byte == b'\r' {
            return Flag::Raised;
        }
        if byte != b' ' && byte != b'\t' && byte != 0x0c {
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
    if meta.require_adjacent_same_kind == Flag::Raised
        && ctx.observed.adjacent_same_kind == Flag::Lowered
    {
        return Flag::Lowered;
    }
    if (gate.flags & FG_HAS_MAX_END) != 0 && ctx.observed.tok.span.end.0 > gate.max_end {
        return Flag::Lowered;
    }
    if ctx.tbytes.len() < usize::from(gate.min_len) {
        return Flag::Lowered;
    }
    if gate.needle_a != 0 {
        let found = if gate.needle_b != 0 {
            memchr::memchr2(gate.needle_a, gate.needle_b, ctx.tbytes).is_some()
        } else {
            memchr::memchr(gate.needle_a, ctx.tbytes).is_some()
        };
        if !found {
            return Flag::Lowered;
        }
    }
    if (gate.flags & FG_HAS_FIRST_BYTE) != 0
        && let Some(&byte) = ctx.tbytes.first()
        && byte < 128
        && bytes::ascii_mask_contains(&clause.first_byte, byte) == Flag::Lowered
    {
        return Flag::Lowered;
    }
    if meta.require_line_head == Flag::Raised
        && is_line_head(ctx.source, ctx.observed.tok.span.start) == Flag::Lowered
    {
        return Flag::Lowered;
    }
    if meta
        .root_matches
        .iter()
        .all(|regex| bytes::compiled_regex_matches(regex, SourceBytes(ctx.tbytes)) == Flag::Raised)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Mutable accumulator tracking AST-owned and flat token-root plan state during screening.
struct PlanState {
    /// Raised when at least one AST-owned token-root clause is active.
    check_tokens: Flag,
    /// Kind mask required by AST-owned token-root clauses.
    tok_mask: KindMask,
    /// Raised when any AST-owned token-root clause requires `TokenSelection::All`.
    tok_whole: Flag,
    /// Union of owner AST kinds required by active AST-owned token-root clauses.
    owner_kind_mask: KindMask,
    /// Raised when at least one active AST-owned token-root clause allows any owner kind.
    all_owners_eligible: Flag,
    /// Raised when at least one flat token-root clause is active.
    has_flat: Flag,
    /// Kind mask required by flat token-root clauses.
    flat_mask: KindMask,
    /// Raised when any flat token-root clause requires `TokenSelection::All`.
    flat_whole: Flag,
    /// Kind mask of tokens to precheck from the file token stream.
    precheck_mask: KindMask,
    /// Subset of `precheck_mask` having at least one active clause WITHOUT `require_adjacent_same_kind`.
    non_adj_precheck_mask: KindMask,
    /// Raised when at least one active AST-owned token-root clause requires `require_adjacent_same_kind`.
    any_adj_precheck: Flag,
    /// Raised when at least one AST-owned token-root clause requires prechecking.
    any_precheck: Flag,
    /// Raised when at least one active AST-owned token-root clause is a wildcard token root (`kinds.is_empty()`).
    any_wildcard_precheck: Flag,
}

/// Insert every bit set in `bits` (at `word_idx`) into `mask`.
#[inline]
fn extend_mask_word(mask: &mut KindMask, word_idx: usize, mut bits: u64) {
    while bits != 0 {
        let Ok(bit) = usize::try_from(bits.trailing_zeros()) else {
            break;
        };
        bits &= bits - 1;
        if let Ok(raw) = u16::try_from((word_idx << 6_u32) | bit) {
            mask.extend([KindBits(raw)]);
        }
    }
}

/// Record owner-kind eligibility for one surviving AST-owned token-root clause.
#[inline]
fn record_owner_eligibility(meta: &TokenRootMeta, state: &mut PlanState) {
    if meta.has_owner_kinds == Flag::Lowered {
        state.all_owners_eligible = Flag::Raised;
    } else {
        let current_words = *state.owner_kind_mask.as_ref();
        let owner_words: &[u64; 16] = (*meta.owner_kinds).as_ref();
        for (word_idx, (&cur, &src)) in current_words.iter().zip(owner_words).enumerate() {
            let added = src & !cur;
            if added != 0 {
                extend_mask_word(&mut state.owner_kind_mask, word_idx, added);
            }
        }
    }
}

/// Borrowed per-token precheck context keeping `dispatch_prechecked_bucket` compact.
struct PrecheckTokenCtx<'a> {
    /// Streamed token and adjacency metadata currently under precheck.
    observed: ObservedToken,
    /// Raw bytes of `observed.tok`.
    tbytes: &'a [u8],
    /// Full file source bytes.
    source: SourceBytes<'a>,
    /// Compiled pack program.
    program: &'a DirectProgram,
}

/// Mutable split-borrowed precheck tables passed to `dispatch_prechecked_bucket` (zero clone).
struct PrecheckDispatchState<'a> {
    /// Per-clause eligibility state for active AST-owned token roots.
    clause_precheck: &'a [PrecheckState],
    /// Per-clause survival flags updated when a candidate token matches.
    clause_survived: &'a mut [Flag],
    /// Lazily populated file line-start offsets.
    line_starts: &'a mut Vec<ryo_language::Count>,
}

/// Dispatch one prechecked file token against a single `FusedBucket` and record surviving clauses.
fn dispatch_prechecked_bucket(
    bucket: &FusedBucket,
    ctx: &PrecheckTokenCtx<'_>,
    live_idxs: &[usize],
    state: &mut PrecheckDispatchState<'_>,
    tok_matched: &mut TokenHitState,
) {
    let line_query = resolve_bucket_line_query(
        bucket,
        ctx.source.0,
        ctx.observed.tok.span.start,
        state.line_starts,
    );
    if let Ok(()) = dispatch_fused_bucket::<()>(
        bucket,
        LiveChunkList::Precomputed(live_idxs),
        ctx.tbytes,
        line_query,
        OwnerKindQuery::None,
        |cid| {
            if state.clause_precheck.get(cid.0) != Some(&PrecheckState::Active) {
                return Ok(());
            }
            if *tok_matched == TokenHitState::Matched
                && state.clause_survived.get(cid.0) == Some(&Flag::Raised)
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
            if precheck_token_matches(ctx, clause, meta, gate) == Flag::Raised {
                if let Some(slot) = state.clause_survived.get_mut(cid.0) {
                    *slot = Flag::Raised;
                }
                *tok_matched = TokenHitState::Matched;
            }
            Ok(())
        },
    ) {
        // Dispatched into bucket with exact lexical and line-number indices (owner_kind handled in O(R + T)).
    }
}

/// Test whether any clause in `chunk` is active in `precheck_states`.
#[inline]
fn chunk_has_precheck(chunk: &FusedRegexChunk, precheck_states: &[PrecheckState]) -> Flag {
    if chunk
        .clauses
        .iter()
        .any(|cid| precheck_states.get(cid.0) == Some(&PrecheckState::Active))
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Append live regex chunk indices for `bucket` into `out`.
fn append_precheck_live_chunks(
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

/// Collect live regex chunk indices for `bucket` into flat `out`, returning `(start, len)`.
fn collect_precheck_live_chunks(
    bucket: &FusedBucket,
    precheck_states: &[PrecheckState],
    out: &mut Vec<usize>,
) -> PrecheckChunkRange {
    let start = out.len();
    append_precheck_live_chunks(bucket, precheck_states, out);
    PrecheckChunkRange {
        scanned: Flag::Raised,
        start: u32::try_from(start).unwrap_or(0),
        len: u16::try_from(out.len().saturating_sub(start)).unwrap_or(0),
    }
}

/// Add every kind in `kinds` that is enabled in `precheck_mask` into `dst`.
#[inline]
fn add_prechecked_kinds(dst: &mut KindMask, kinds: &[KindBits], precheck_mask: KindMask) {
    for &kind in kinds {
        if precheck_mask[kind] == Flag::Raised {
            dst.extend([kind]);
        }
    }
}

/// Compact `scratch.active_token_roots` to only surviving clauses and update `state`.
fn compact_surviving_token_roots(
    scratch: &mut ScreenWorkerScratch,
    program: &DirectProgram,
    state: &mut PlanState,
) {
    let mut write_idx = 0_usize;
    let total = scratch.active_token_roots.len();
    for read_idx in 0..total {
        let Some(&cid) = scratch.active_token_roots.get(read_idx) else {
            continue;
        };
        let Some(clause) = program.body.clauses.get(cid.0) else {
            continue;
        };
        let TokenRootPresence::Token(meta) = &clause.token_root else {
            continue;
        };
        if scratch.tok_clause_survived.get(cid.0) == Some(&Flag::Raised) {
            state.check_tokens = Flag::Raised;
            record_owner_eligibility(meta, state);
            if meta.kinds.is_empty() {
                state.tok_whole = Flag::Raised;
            } else {
                add_prechecked_kinds(&mut state.tok_mask, &meta.kinds, state.precheck_mask);
            }
            if meta.whole_tokens == Flag::Raised {
                state.tok_whole = Flag::Raised;
            }
            if let Some(slot) = scratch.active_token_roots.get_mut(write_idx) {
                *slot = cid;
            }
            write_idx += 1;
        }
    }
    scratch.active_token_roots.truncate(write_idx);
}

/// Evaluate one prechecked token against kind-indexed and wildcard buckets in O(1) + O(matches).
fn precheck_one_token(
    observed: ObservedToken,
    source: SourceBytes<'_>,
    program: &DirectProgram,
    state: &PlanState,
    any_owner: &mut OwnerBucketPrecheck,
    scratch: &mut ScreenWorkerScratch,
) -> Flag {
    let tok = observed.tok;
    let slice = usize::try_from(tok.span.start.0)
        .ok()
        .zip(usize::try_from(tok.span.end.0).ok())
        .and_then(|(lo, hi)| source.0.get(lo..hi));
    let Some(tbytes) = slice else {
        return Flag::Lowered;
    };
    let tok_ctx = PrecheckTokenCtx {
        observed,
        tbytes,
        source,
        program,
    };
    let mut tok_matched = TokenHitState::Unmatched;
    let tk = usize::from(u16::from(tok.kind));
    if let Some(bucket) = program.body.node_token_dispatch.get(tk)
        && bucket.is_empty() == Flag::Lowered
    {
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
        if bucket.owner_kind.is_empty() == Flag::Lowered
            && let Some(owner_state) = scratch.precheck_owner_by_kind.get_mut(tk)
        {
            if owner_state.initialized == Flag::Lowered {
                init_owner_precheck(bucket, program, &scratch.tok_clause_precheck, owner_state);
                scratch.precheck_touched_owners.push(tk);
            }
            if observe_owner_token(source, observed, owner_state) == Flag::Raised {
                tok_matched = TokenHitState::Matched;
            }
        }
        let lo = usize::try_from(range.start).unwrap_or(0);
        let hi = lo + usize::from(range.len);
        let live_idxs = if range.len == 0 {
            &[][..]
        } else {
            scratch.precheck_live_chunks.get(lo..hi).unwrap_or(&[][..])
        };
        let mut dispatch_state = PrecheckDispatchState {
            clause_precheck: &scratch.tok_clause_precheck,
            clause_survived: &mut scratch.tok_clause_survived,
            line_starts: &mut scratch.precheck_line_starts,
        };
        dispatch_prechecked_bucket(
            bucket,
            &tok_ctx,
            live_idxs,
            &mut dispatch_state,
            &mut tok_matched,
        );
    }
    if state.any_wildcard_precheck == Flag::Raised
        && program.body.node_any_token_dispatch.is_empty() == Flag::Lowered
    {
        if any_owner.initialized == Flag::Raised
            && observe_owner_token(source, observed, any_owner) == Flag::Raised
        {
            tok_matched = TokenHitState::Matched;
        }
        let mut dispatch_state = PrecheckDispatchState {
            clause_precheck: &scratch.tok_clause_precheck,
            clause_survived: &mut scratch.tok_clause_survived,
            line_starts: &mut scratch.precheck_line_starts,
        };
        dispatch_prechecked_bucket(
            &program.body.node_any_token_dispatch,
            &tok_ctx,
            &scratch.precheck_live_any_chunks,
            &mut dispatch_state,
            &mut tok_matched,
        );
    }
    if tok_matched == TokenHitState::Matched {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Stream `scratch.tok_precheck` through the precheck dispatch tables, collecting surviving spans.
fn stream_prechecked_tokens(
    scratch: &mut ScreenWorkerScratch,
    program: &DirectProgram,
    source: SourceBytes<'_>,
    state: &PlanState,
    any_owner: &mut OwnerBucketPrecheck,
) {
    let check_adj = state.any_adj_precheck == Flag::Raised;
    let mut prev_any = PrevTokenKind::None;
    let mut prev_sig = PrevTokenKind::None;
    let prechecked = scratch.tok_precheck.len();
    for idx in 0..prechecked {
        let Some(&tok) = scratch.tok_precheck.get(idx) else {
            continue;
        };
        let adjacent_same_kind = if check_adj {
            let adj = prev_any == PrevTokenKind::Kind(tok.kind)
                || (tok.significance == TokenSignificance::Significant
                    && prev_sig == PrevTokenKind::Kind(tok.kind));
            prev_any = PrevTokenKind::Kind(tok.kind);
            if tok.significance == TokenSignificance::Significant {
                prev_sig = PrevTokenKind::Kind(tok.kind);
            }
            if adj { Flag::Raised } else { Flag::Lowered }
        } else {
            Flag::Lowered
        };
        if state.any_wildcard_precheck == Flag::Lowered {
            if state.precheck_mask[tok.kind] == Flag::Lowered {
                continue;
            }
            if adjacent_same_kind == Flag::Lowered
                && state.non_adj_precheck_mask[tok.kind] == Flag::Lowered
            {
                continue;
            }
        }
        let observed = ObservedToken {
            tok,
            adjacent_same_kind,
        };
        if precheck_one_token(observed, source, program, state, any_owner, scratch) == Flag::Raised
        {
            scratch.active_tok_spans.push(tok.span);
        }
    }
}

/// Stream each selected file token ONCE into `node_token_dispatch[tok.kind]` (and
/// `node_any_token_dispatch` when wildcard token roots are active) to activate matching
/// AST-owned token-root clauses and collect exact candidate spans (zero subtree rescans).
fn filter_prechecked_token_roots<T>(
    tree: &T,
    scratch: &mut ScreenWorkerScratch,
    program: &DirectProgram,
    source: SourceBytes<'_>,
    state: &mut PlanState,
) where
    T: SyntaxTreeServicePort,
{
    let clause_count = program.body.clauses.len();
    scratch.tok_clause_survived.clear();
    scratch
        .tok_clause_survived
        .resize(clause_count, Flag::Lowered);
    scratch.tok_clause_precheck.clear();
    scratch
        .tok_clause_precheck
        .resize(clause_count, PrecheckState::Inactive);
    for &cid in &scratch.active_token_roots {
        if let Some(clause) = program.body.clauses.get(cid.0)
            && matches!(&clause.token_root, TokenRootPresence::Token(_))
            && let Some(slot) = scratch.tok_clause_precheck.get_mut(cid.0)
        {
            *slot = PrecheckState::Active;
        }
    }
    scratch.tok_precheck.clear();
    let precheck_selection =
        if state.any_wildcard_precheck == Flag::Raised || state.any_adj_precheck == Flag::Raised {
            TokenSelection::All
        } else {
            TokenSelection::Only(state.precheck_mask)
        };
    tree.file_tokens(precheck_selection, &mut scratch.tok_precheck);
    let kind_buckets = program.body.node_token_dispatch.len();
    reset_precheck_scratch(scratch, kind_buckets);
    let run_any = if state.any_wildcard_precheck == Flag::Raised
        && program.body.node_any_token_dispatch.is_empty() == Flag::Lowered
    {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let mut any_owner = OwnerBucketPrecheck::empty();
    if run_any == Flag::Raised {
        append_precheck_live_chunks(
            &program.body.node_any_token_dispatch,
            &scratch.tok_clause_precheck,
            &mut scratch.precheck_live_any_chunks,
        );
        if program.body.node_any_token_dispatch.owner_kind.is_empty() == Flag::Lowered {
            init_owner_precheck(
                &program.body.node_any_token_dispatch,
                program,
                &scratch.tok_clause_precheck,
                &mut any_owner,
            );
        }
    }
    stream_prechecked_tokens(scratch, program, source, state, &mut any_owner);
    let owner_count = scratch.precheck_touched_owners.len();
    for idx in 0..owner_count {
        let Some(&tk) = scratch.precheck_touched_owners.get(idx) else {
            continue;
        };
        if let (Some(bucket), Some(&owner_state)) = (
            program.body.node_token_dispatch.get(tk),
            scratch.precheck_owner_by_kind.get(tk),
        ) {
            mark_surviving_owner_clauses(bucket, program, owner_state, scratch);
        }
    }
    if any_owner.initialized == Flag::Raised {
        mark_surviving_owner_clauses(
            &program.body.node_any_token_dispatch,
            program,
            any_owner,
            scratch,
        );
    }
    compact_surviving_token_roots(scratch, program, state);
}

/// Register one admitted token-root clause into `state` and `scratch` if its token kinds exist in `tree`.
fn register_token_root_clause<T>(
    tree: &T,
    token_masks: &TokenKindMasks,
    scratch: &mut ScreenWorkerScratch,
    program: &DirectProgram,
    cid: ClauseId,
    state: &mut PlanState,
) where
    T: SyntaxTreeServicePort,
{
    let idx = cid.0;
    let Some(clause) = program.body.clauses.get(idx) else {
        return;
    };
    let TokenRootPresence::Token(meta) = &clause.token_root else {
        return;
    };
    let admitted = scratch
        .admitted_bits
        .get(idx >> 6_u32)
        .is_some_and(|word| (word.0 & (1_u64 << (idx & 63))) != 0);
    if !admitted {
        return;
    }
    let mut active = Flag::Lowered;
    let mut matched_mask = KindMask::EMPTY;
    if meta.kinds.is_empty() {
        active = Flag::Raised;
    } else {
        let has_bulk = token_masks.availability == MaskAvailability::Supported;
        for &kind in &meta.kinds {
            let present = if meta.require_adjacent_same_kind == Flag::Raised {
                if has_bulk {
                    token_masks.adjacent[kind]
                } else {
                    tree.has_token_kind(kind)
                }
            } else if has_bulk {
                token_masks.present[kind]
            } else {
                tree.has_token_kind(kind)
            };
            if present == Flag::Raised {
                matched_mask.extend([kind]);
                active = Flag::Raised;
            }
        }
    }
    if active == Flag::Lowered {
        return;
    }
    if meta.flat_scope == Flag::Raised {
        state.has_flat = Flag::Raised;
        if meta.kinds.is_empty() {
            state.flat_whole = Flag::Raised;
        } else {
            for &kind in &meta.kinds {
                if matched_mask[kind] == Flag::Raised {
                    state.flat_mask.extend([kind]);
                }
            }
        }
        scratch.active_flat_token_roots.push(cid);
        return;
    }
    if meta.require_adjacent_same_kind == Flag::Raised {
        state.any_adj_precheck = Flag::Raised;
    }
    if meta.kinds.is_empty() {
        state.any_wildcard_precheck = Flag::Raised;
        state.any_precheck = Flag::Raised;
    } else {
        for &kind in &meta.kinds {
            if matched_mask[kind] == Flag::Raised {
                state.precheck_mask.extend([kind]);
                if meta.require_adjacent_same_kind == Flag::Lowered {
                    state.non_adj_precheck_mask.extend([kind]);
                }
                state.any_precheck = Flag::Raised;
            }
        }
    }
    scratch.active_token_roots.push(cid);
}

/// Build the per-file `TokenRootPlan` and populate active token-root slices in `scratch`.
pub(super) fn build_token_root_plan<T>(
    tree: &T,
    scratch: &mut ScreenWorkerScratch,
    program: &DirectProgram,
    source: SourceBytes<'_>,
    token_masks: &TokenKindMasks,
) -> TokenRootPlan
where
    T: SyntaxTreeServicePort,
{
    let mut state = PlanState {
        check_tokens: Flag::Lowered,
        tok_mask: KindMask::EMPTY,
        tok_whole: Flag::Lowered,
        owner_kind_mask: KindMask::EMPTY,
        all_owners_eligible: Flag::Lowered,
        has_flat: Flag::Lowered,
        flat_mask: KindMask::EMPTY,
        flat_whole: Flag::Lowered,
        precheck_mask: KindMask::EMPTY,
        non_adj_precheck_mask: KindMask::EMPTY,
        any_adj_precheck: Flag::Lowered,
        any_precheck: Flag::Lowered,
        any_wildcard_precheck: Flag::Lowered,
    };
    scratch.active_token_roots.clear();
    scratch.active_flat_token_roots.clear();
    scratch.active_tok_spans.clear();
    if scratch.has_token_roots == Flag::Raised {
        let queried_masks;
        let masks = if token_masks.availability == MaskAvailability::Supported {
            token_masks
        } else {
            queried_masks = tree.token_kind_masks();
            &queried_masks
        };
        for &cid in &program.body.token_root_clauses {
            register_token_root_clause(tree, masks, scratch, program, cid, &mut state);
        }
        if state.any_precheck == Flag::Raised {
            filter_prechecked_token_roots(tree, scratch, program, source, &mut state);
        }
    }
    if scratch.active_tok_spans.is_empty() {
        scratch.has_exact_tok_spans = Flag::Lowered;
    } else {
        let strictly_sorted = scratch.active_tok_spans.windows(2).all(|pair| {
            matches!(
                pair,
                [lhs, rhs] if (lhs.start.0, lhs.end.0) < (rhs.start.0, rhs.end.0)
            )
        });
        if !strictly_sorted {
            scratch
                .active_tok_spans
                .sort_unstable_by_key(|span| (span.start.0, span.end.0));
            scratch.active_tok_spans.dedup();
        }
        scratch.has_exact_tok_spans = Flag::Raised;
    }
    TokenRootPlan {
        check_tokens: state.check_tokens,
        selection: if state.tok_whole == Flag::Raised {
            TokenSelection::All
        } else {
            TokenSelection::Only(state.tok_mask)
        },
        owner_kind_mask: state.owner_kind_mask,
        all_owners_eligible: state.all_owners_eligible,
        has_flat_tokens: state.has_flat,
        flat_selection: if state.flat_whole == Flag::Raised {
            TokenSelection::All
        } else {
            TokenSelection::Only(state.flat_mask)
        },
    }
}
