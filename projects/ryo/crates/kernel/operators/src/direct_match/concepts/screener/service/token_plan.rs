//! Per-file indexed token-root scan plan construction for `ScreenerService` (zero `clauses x tokens` scan).

use super::bytes;
use crate::direct_match::concepts::screener::types::{
    PrecheckState, ScreenWorkerScratch, TokenRootPlan,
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
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, SyntaxToken, TokenSelection};
use ryo_language::{Count, Flag, KindBits, Offset};

/// Whether a prechecked file token matched at least one candidate AST-owned token-root clause.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TokenHitState {
    /// No candidate clause has matched this token yet.
    Unmatched,
    /// At least one candidate clause matched this token.
    Matched,
}

/// Test whether `start` is preceded only by horizontal whitespace back to the start of its line.
#[inline]
fn is_line_head(source: SourceBytes<'_>, start: Offset) -> Flag {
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

/// Test whether a candidate precheck token satisfies a token-root clause's fast gate and regexes.
#[inline]
fn precheck_token_matches(
    source: SourceBytes<'_>,
    tok: SyntaxToken,
    tbytes: &[u8],
    clause: &CompiledClause,
    meta: &TokenRootMeta,
    gate: ClauseFastGate,
) -> Flag {
    if (gate.flags & FG_HAS_MAX_END) != 0 && tok.span.end.0 > gate.max_end {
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
        && bytes::ascii_mask_contains(&clause.first_byte, byte) == Flag::Lowered
    {
        return Flag::Lowered;
    }
    if meta.require_line_head == Flag::Raised
        && is_line_head(source, tok.span.start) == Flag::Lowered
    {
        return Flag::Lowered;
    }
    if meta
        .root_matches
        .iter()
        .all(|regex| bytes::compiled_regex_matches(regex, SourceBytes(tbytes)) == Flag::Raised)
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
    /// Token currently under precheck.
    tok: SyntaxToken,
    /// Raw bytes of `tok`.
    tbytes: &'a [u8],
    /// Full file source bytes.
    source: SourceBytes<'a>,
    /// Compiled pack program.
    program: &'a DirectProgram,
}

/// Per-bucket `O(R + T)` precheck summary for clauses indexed solely by owning AST kind.
#[derive(Clone, Copy)]
struct OwnerBucketPrecheck {
    /// Raised once `bucket.owner_kind` has been summarized for this bucket.
    initialized: Flag,
    /// Raised when at least one active owner-kind clause does not require line-head position.
    has_any: Flag,
    /// Largest `max_end` (`u32::MAX` if unbounded) among active non-line-head owner-kind clauses.
    max_any_end: u32,
    /// Raised when at least one active owner-kind clause requires line-head position.
    has_line_head: Flag,
    /// Largest `max_end` (`u32::MAX` if unbounded) among active line-head owner-kind clauses.
    max_line_head_end: u32,
    /// Raised once at least one token in this bucket was observed.
    seen_any: Flag,
    /// Smallest `tok.span.end.0` observed among tokens in this bucket.
    min_any_end: u32,
    /// Raised once at least one line-head token in this bucket was observed.
    seen_line_head: Flag,
    /// Smallest `tok.span.end.0` observed among line-head tokens in this bucket.
    min_line_head_end: u32,
}

impl OwnerBucketPrecheck {
    /// Construct an uninitialized empty owner-bucket precheck state.
    const fn empty() -> Self {
        Self {
            initialized: Flag::Lowered,
            has_any: Flag::Lowered,
            max_any_end: 0,
            has_line_head: Flag::Lowered,
            max_line_head_end: 0,
            seen_any: Flag::Lowered,
            min_any_end: u32::MAX,
            seen_line_head: Flag::Lowered,
            min_line_head_end: u32::MAX,
        }
    }
}

/// Summarize `bucket.owner_kind` ONCE in `O(R_bucket)` to avoid per-token `Θ(R * T)` scans.
fn init_owner_precheck(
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
        if meta.require_line_head == Flag::Raised {
            if state.has_line_head == Flag::Lowered || max_end > state.max_line_head_end {
                state.max_line_head_end = max_end;
            }
            state.has_line_head = Flag::Raised;
        } else {
            if state.has_any == Flag::Lowered || max_end > state.max_any_end {
                state.max_any_end = max_end;
            }
            state.has_any = Flag::Raised;
        }
    }
}

/// Record one prechecked token against an initialized `OwnerBucketPrecheck` in `O(1)`.
#[inline]
fn observe_owner_token(
    source: SourceBytes<'_>,
    tok: SyntaxToken,
    state: &mut OwnerBucketPrecheck,
) -> Flag {
    if state.has_any == Flag::Lowered && state.has_line_head == Flag::Lowered {
        return Flag::Lowered;
    }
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
    if state.has_line_head == Flag::Raised && is_line_head(source, tok.span.start) == Flag::Raised {
        if state.seen_line_head == Flag::Lowered || end < state.min_line_head_end {
            state.min_line_head_end = end;
        }
        state.seen_line_head = Flag::Raised;
        if end <= state.max_line_head_end {
            matched = Flag::Raised;
        }
    }
    matched
}

/// Mark surviving owner-kind clauses for one bucket ONCE in `O(R_bucket)` after token streaming.
fn mark_surviving_owner_clauses(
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
        let survived = if meta.require_line_head == Flag::Raised {
            state.seen_line_head == Flag::Raised && state.min_line_head_end <= max_end
        } else {
            state.min_any_end <= max_end
        };
        if survived && let Some(slot) = scratch.tok_clause_survived.get_mut(cid.0) {
            *slot = Flag::Raised;
        }
    }
}

/// Dispatch one prechecked file token against a single `FusedBucket` and record surviving clauses.
fn dispatch_prechecked_bucket(
    bucket: &FusedBucket,
    ctx: &PrecheckTokenCtx<'_>,
    live_idxs: &[usize],
    line_starts: &mut Vec<Count>,
    scratch: &mut ScreenWorkerScratch,
    tok_matched: &mut TokenHitState,
) {
    let line_query =
        resolve_bucket_line_query(bucket, ctx.source.0, ctx.tok.span.start, line_starts);
    if let Ok(()) = dispatch_fused_bucket::<()>(
        bucket,
        LiveChunkList::Precomputed(live_idxs),
        ctx.tbytes,
        line_query,
        OwnerKindQuery::None,
        |cid| {
            if scratch.tok_clause_precheck.get(cid.0) != Some(&PrecheckState::Active) {
                return Ok(());
            }
            if *tok_matched == TokenHitState::Matched
                && scratch.tok_clause_survived.get(cid.0) == Some(&Flag::Raised)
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
            if precheck_token_matches(ctx.source, ctx.tok, ctx.tbytes, clause, meta, gate)
                == Flag::Raised
            {
                if let Some(slot) = scratch.tok_clause_survived.get_mut(cid.0) {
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

/// Collect live regex chunk indices for `bucket` against `tok_clause_precheck`.
fn collect_precheck_live_chunks(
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

/// Mutable per-file bucket scan caches used across the single-pass token precheck loop.
struct TokenPrecheckCaches {
    /// Live regex chunk indices lazily populated per token kind.
    live_by_kind: Vec<Vec<usize>>,
    /// Per-token-kind lazy initialization marker for `live_by_kind`.
    kind_scanned: Vec<Flag>,
    /// Per-token-kind `O(R + T)` owner-kind bucket precheck summaries.
    owner_by_kind: Vec<OwnerBucketPrecheck>,
    /// Token kinds whose `owner_by_kind` entry was initialized during token streaming.
    touched_owner_kinds: Vec<usize>,
    /// Live regex chunk indices for `node_any_token_dispatch`.
    live_any_chunks: Vec<usize>,
    /// `O(R + T)` owner-kind summary for `node_any_token_dispatch`.
    any_owner: OwnerBucketPrecheck,
    /// Raised when wildcard token-root dispatch is active for this file.
    run_any: Flag,
    /// Lazily populated file line-start byte offsets.
    line_starts: Vec<Count>,
}

/// Evaluate one prechecked token against kind-indexed and wildcard buckets in O(1) + O(matches).
fn precheck_one_token(
    tok: SyntaxToken,
    source: SourceBytes<'_>,
    program: &DirectProgram,
    caches: &mut TokenPrecheckCaches,
    scratch: &mut ScreenWorkerScratch,
) {
    let slice = usize::try_from(tok.span.start.0)
        .ok()
        .zip(usize::try_from(tok.span.end.0).ok())
        .and_then(|(lo, hi)| source.0.get(lo..hi));
    let Some(tbytes) = slice else {
        return;
    };
    let tok_ctx = PrecheckTokenCtx {
        tok,
        tbytes,
        source,
        program,
    };
    let mut tok_matched = TokenHitState::Unmatched;
    let tk = usize::from(u16::from(tok.kind));
    if let Some(bucket) = program.body.node_token_dispatch.get(tk)
        && bucket.is_empty() == Flag::Lowered
    {
        if caches.kind_scanned.get(tk).copied() == Some(Flag::Lowered) {
            if let Some(flag) = caches.kind_scanned.get_mut(tk) {
                *flag = Flag::Raised;
            }
            if let Some(live_idxs) = caches.live_by_kind.get_mut(tk) {
                collect_precheck_live_chunks(bucket, &scratch.tok_clause_precheck, live_idxs);
            }
        }
        if bucket.owner_kind.is_empty() == Flag::Lowered
            && let Some(owner_state) = caches.owner_by_kind.get_mut(tk)
        {
            if owner_state.initialized == Flag::Lowered {
                init_owner_precheck(bucket, program, &scratch.tok_clause_precheck, owner_state);
                caches.touched_owner_kinds.push(tk);
            }
            if observe_owner_token(source, tok, owner_state) == Flag::Raised {
                tok_matched = TokenHitState::Matched;
            }
        }
        let live_idxs = caches.live_by_kind.get(tk).map_or(&[][..], Vec::as_slice);
        dispatch_prechecked_bucket(
            bucket,
            &tok_ctx,
            live_idxs,
            &mut caches.line_starts,
            scratch,
            &mut tok_matched,
        );
    }
    if caches.run_any == Flag::Raised {
        if caches.any_owner.initialized == Flag::Raised
            && observe_owner_token(source, tok, &mut caches.any_owner) == Flag::Raised
        {
            tok_matched = TokenHitState::Matched;
        }
        dispatch_prechecked_bucket(
            &program.body.node_any_token_dispatch,
            &tok_ctx,
            &caches.live_any_chunks,
            &mut caches.line_starts,
            scratch,
            &mut tok_matched,
        );
    }
    if tok_matched == TokenHitState::Matched {
        scratch.active_tok_spans.push(tok.span);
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
    let precheck_selection = if state.any_wildcard_precheck == Flag::Raised {
        TokenSelection::All
    } else {
        TokenSelection::Only(state.precheck_mask)
    };
    tree.file_tokens(precheck_selection, &mut scratch.tok_precheck);
    let kind_buckets = program.body.node_token_dispatch.len();
    let run_any = if state.any_wildcard_precheck == Flag::Raised
        && program.body.node_any_token_dispatch.is_empty() == Flag::Lowered
    {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let mut caches = TokenPrecheckCaches {
        live_by_kind: vec![Vec::new(); kind_buckets],
        kind_scanned: vec![Flag::Lowered; kind_buckets],
        owner_by_kind: vec![OwnerBucketPrecheck::empty(); kind_buckets],
        touched_owner_kinds: Vec::new(),
        live_any_chunks: Vec::new(),
        any_owner: OwnerBucketPrecheck::empty(),
        run_any,
        line_starts: Vec::new(),
    };
    if caches.run_any == Flag::Raised {
        collect_precheck_live_chunks(
            &program.body.node_any_token_dispatch,
            &scratch.tok_clause_precheck,
            &mut caches.live_any_chunks,
        );
        if program.body.node_any_token_dispatch.owner_kind.is_empty() == Flag::Lowered {
            init_owner_precheck(
                &program.body.node_any_token_dispatch,
                program,
                &scratch.tok_clause_precheck,
                &mut caches.any_owner,
            );
        }
    }
    let prechecked = scratch.tok_precheck.len();
    for idx in 0..prechecked {
        let Some(&tok) = scratch.tok_precheck.get(idx) else {
            continue;
        };
        precheck_one_token(tok, source, program, &mut caches, scratch);
    }
    for tk in caches.touched_owner_kinds {
        if let (Some(bucket), Some(&owner_state)) = (
            program.body.node_token_dispatch.get(tk),
            caches.owner_by_kind.get(tk),
        ) {
            mark_surviving_owner_clauses(bucket, program, owner_state, scratch);
        }
    }
    if caches.any_owner.initialized == Flag::Raised {
        mark_surviving_owner_clauses(
            &program.body.node_any_token_dispatch,
            program,
            caches.any_owner,
            scratch,
        );
    }
    compact_surviving_token_roots(scratch, program, state);
}

/// Register one admitted token-root clause into `state` and `scratch` if its token kinds exist in `tree`.
fn register_token_root_clause<T>(
    tree: &T,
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
        let token_masks = tree.token_kind_masks();
        for &kind in &meta.kinds {
            let present = if meta.require_adjacent_same_kind == Flag::Raised {
                match token_masks.availability {
                    ryo_language::walk::concepts::syntax_tree::schema::MaskAvailability::Supported => {
                        token_masks.adjacent[kind]
                    }
                    ryo_language::walk::concepts::syntax_tree::schema::MaskAvailability::Unsupported => {
                        tree.has_token_kind(kind)
                    }
                }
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
    if meta.kinds.is_empty() {
        state.any_wildcard_precheck = Flag::Raised;
        state.any_precheck = Flag::Raised;
    } else {
        for &kind in &meta.kinds {
            if matched_mask[kind] == Flag::Raised {
                state.precheck_mask.extend([kind]);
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
        any_precheck: Flag::Lowered,
        any_wildcard_precheck: Flag::Lowered,
    };
    scratch.active_token_roots.clear();
    scratch.active_flat_token_roots.clear();
    scratch.active_tok_spans.clear();
    if scratch.has_token_roots == Flag::Raised {
        for &cid in &program.body.token_root_clauses {
            register_token_root_clause(tree, scratch, program, cid, &mut state);
        }
        if state.any_precheck == Flag::Raised {
            filter_prechecked_token_roots(tree, scratch, program, source, &mut state);
        }
    }
    if scratch.active_tok_spans.is_empty() {
        scratch.active_tok_spans.clear();
        scratch.has_exact_tok_spans = Flag::Lowered;
    } else {
        scratch
            .active_tok_spans
            .sort_unstable_by_key(|span| (span.start.0, span.end.0));
        scratch.active_tok_spans.dedup();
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
