//! Per-file indexed token-root scan plan construction for `ScreenerService` (zero `clauses x tokens` scan).

use super::super::types::{
    KindBucketCount, MaxEndOffset, ObservedToken, OwnerBucketPrecheck, OwnerKindWords,
    OwnerMaskBuilder, PlanState, PrecheckDispatchState, PrecheckState, PrecheckTokenCtx,
    PrevTokenKind, RawBitMask, TablePrepareCtx, TokenHitState, TokenKindIndex, TokenPlanBuilder,
    TokenRootPlan, WordIndex,
};
use super::precheck_bucket;
use crate::direct_match::concepts::program_ir::schema::{
    AdjacentSameKind, TokenRootMeta, TokenRootPresence,
};
use crate::direct_match::concepts::vm_fused::schema::{LineNumberQuery, LiveChunkList};
use crate::direct_match::concepts::vm_ir::schema::{ClauseId, SourceBytes};
use crate::direct_match::schema::DirectProgram;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{
    EMPTY_KIND_MASK,
    KindMask, MaskAvailability, TokenKindMasks, TokenSelection, TokenSignificance,
};
use ryo_language::{Flag, KindBits};

/// Retained capacity cap for `ScreenWorkerScratch::active_token_roots` across files.
const ACTIVE_TOKEN_ROOTS_RETAIN_CAP: usize = 512;
/// Retained capacity cap for `tok_precheck` and `active_tok_spans` across files on a worker.
const TOK_PRECHECK_RETAIN_CAP: usize = 131_072;
/// Bit shift converting a word index into its base syntax kind / clause index.
const WORD_SHIFT: u32 = 6;
/// Bit mask extracting the lane offset inside one 64-bit word.
const WORD_MASK: usize = 63;

/// Construct an empty per-file token-root plan accumulator.
const fn empty_plan_state() -> PlanState {
    PlanState {
        check_tokens: Flag::Lowered,
        tok_mask: EMPTY_KIND_MASK,
        tok_whole: Flag::Lowered,
        owner_kind_words: OwnerKindWords([0_u64; 16]),
        all_owners_eligible: Flag::Lowered,
        has_flat: Flag::Lowered,
        flat_mask: EMPTY_KIND_MASK,
        flat_whole: Flag::Lowered,
        precheck_mask: EMPTY_KIND_MASK,
        non_adj_precheck_mask: EMPTY_KIND_MASK,
        prior_adj_mask: EMPTY_KIND_MASK,
        any_prior_adj: Flag::Lowered,
        any_prev_adj: Flag::Lowered,
        any_non_adj: Flag::Lowered,
        any_precheck: Flag::Lowered,
        any_wildcard_precheck: Flag::Lowered,
        any_bucket_line_exact: Flag::Lowered,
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

impl OwnerMaskBuilder {
    /// Insert every bit set in `bits` (at `word_idx`) into `self.mask`.
    #[inline]
    fn add_word(&mut self, word_idx: WordIndex, bits: RawBitMask) {
        let mut rem = bits.0;
        while rem != 0 {
            let Ok(bit) = usize::try_from(rem.trailing_zeros()) else {
                break;
            };
            rem &= rem - 1;
            if let Ok(raw) = u16::try_from((word_idx.0 << WORD_SHIFT) | bit) {
                self.mask.extend([KindBits(raw)]);
            }
        }
    }
}

impl TokenPlanBuilder<'_> {
    /// Record owner-kind eligibility for one surviving AST-owned token-root clause.
    #[inline]
    fn record_owner_eligibility(&mut self, meta: &TokenRootMeta) {
        if meta.has_owner_kinds == Flag::Lowered {
            self.state.all_owners_eligible = Flag::Raised;
        } else {
            let owner_words: &[u64; 16] = (*meta.owner_kinds).as_ref();
            for (dst, &src) in self.state.owner_kind_words.0.iter_mut().zip(owner_words) {
                *dst |= src;
            }
        }
    }

    /// Add every kind in `kinds` that is enabled in `self.state.precheck_mask` into `self.state.tok_mask`.
    #[inline]
    fn add_prechecked_kinds(&mut self, kinds: &[KindBits]) {
        for &kind in kinds {
            if self.state.precheck_mask[kind] == Flag::Raised {
                self.state.tok_mask.extend([kind]);
            }
        }
    }

    /// Record one admitted clause with resolved `matched_mask` into flat or AST-owned plan state.
    fn record_active_clause(
        &mut self,
        cid: ClauseId,
        meta: &TokenRootMeta,
        matched_mask: KindMask,
    ) {
        if meta.flat_scope == Flag::Raised {
            self.state.has_flat = Flag::Raised;
            if meta.kinds.is_empty() {
                self.state.flat_whole = Flag::Raised;
            } else {
                for &kind in &meta.kinds {
                    if matched_mask[kind] == Flag::Raised {
                        self.state.flat_mask.extend([kind]);
                    }
                }
            }
            self.scratch.active_flat_token_roots.push(cid);
            return;
        }
        match meta.require_adjacent_same_kind {
            AdjacentSameKind::Prior => self.state.any_prior_adj = Flag::Raised,
            AdjacentSameKind::Prev => self.state.any_prev_adj = Flag::Raised,
            AdjacentSameKind::None => {}
        }
        if meta.kinds.is_empty() {
            self.state.any_wildcard_precheck = Flag::Raised;
            self.state.any_precheck = Flag::Raised;
        } else {
            for &kind in &meta.kinds {
                if matched_mask[kind] == Flag::Raised {
                    self.state.precheck_mask.extend([kind]);
                    match meta.require_adjacent_same_kind {
                        AdjacentSameKind::None => {
                            self.state.non_adj_precheck_mask.extend([kind]);
                            self.state.any_non_adj = Flag::Raised;
                        }
                        AdjacentSameKind::Prior => self.state.prior_adj_mask.extend([kind]),
                        AdjacentSameKind::Prev => {}
                    }
                    self.state.any_precheck = Flag::Raised;
                }
            }
        }
        self.scratch.active_token_roots.push(cid);
    }

    /// Initialize per-clause precheck states and wildcard bucket summaries before streaming tokens.
    fn prepare_precheck_state(&mut self) {
        let clause_count = self.program.body.clauses.len();
        if self.scratch.tok_clause_survived.len() < clause_count {
            self.scratch
                .tok_clause_survived
                .resize(clause_count, Flag::Lowered);
        }
        if self.scratch.tok_clause_precheck.len() < clause_count {
            self.scratch
                .tok_clause_precheck
                .resize(clause_count, PrecheckState::Inactive);
        }
        for &cid in &self.scratch.active_token_roots {
            if let Some(clause) = self.program.body.clauses.get(cid.0)
                && matches!(&clause.token_root, TokenRootPresence::Token(_))
                && let Some(slot) = self.scratch.tok_clause_precheck.get_mut(cid.0)
            {
                *slot = PrecheckState::Active;
            }
        }
        let kind_buckets = KindBucketCount(self.program.body.node_token_dispatch.len());
        self.scratch.reset_precheck_scratch(kind_buckets);
        if self.state.any_wildcard_precheck == Flag::Raised
            && precheck_bucket::bucket_is_empty(&self.program.body.node_any_token_dispatch)
                == Flag::Lowered
        {
            self.state.any_bucket_line_exact = self
                .scratch
                .bucket_has_active_line_exact(&self.program.body.node_any_token_dispatch);
            self.scratch
                .append_precheck_live_any_chunks(&self.program.body.node_any_token_dispatch);
            if !self
                .program
                .body
                .node_any_token_dispatch
                .owner_kind
                .map
                .is_empty()
            {
                self.any_owner.init_from_bucket(
                    &self.program.body.node_any_token_dispatch,
                    self.program,
                    &self.scratch.tok_clause_precheck,
                );
            }
        }
    }

    /// Evaluate one prechecked token against kind-indexed and wildcard buckets in O(1) + O(matches).
    fn precheck_one_token(&mut self, observed: ObservedToken, source: SourceBytes<'_>) -> Flag {
        let tok = observed.tok;
        let tk = TokenKindIndex(usize::from(u16::from(tok.kind)));
        let has_kind_bucket = self
            .program
            .body
            .node_token_dispatch
            .get(tk.0)
            .is_some_and(|bucket| precheck_bucket::bucket_is_empty(bucket) == Flag::Lowered);
        let has_wild_bucket = self.state.any_wildcard_precheck == Flag::Raised
            && precheck_bucket::bucket_is_empty(&self.program.body.node_any_token_dispatch)
                == Flag::Lowered;
        if !has_kind_bucket && !has_wild_bucket {
            return Flag::Lowered;
        }
        let (Ok(lo), Ok(hi)) = (
            usize::try_from(tok.span.start.0),
            usize::try_from(tok.span.end.0),
        ) else {
            return Flag::Lowered;
        };
        let Some(tbytes) = source.0.get(lo..hi) else {
            return Flag::Lowered;
        };
        let tok_ctx = PrecheckTokenCtx {
            observed,
            tbytes: SourceBytes(tbytes),
            source,
            program: self.program,
        };
        let mut tok_matched = TokenHitState::Unmatched;
        if has_kind_bucket
            && let Some(bucket) = self.program.body.node_token_dispatch.get(tk.0)
            && self.scratch.precheck_kind_bucket(tk, bucket, &tok_ctx) == TokenHitState::Matched
        {
            tok_matched = TokenHitState::Matched;
        }
        if has_wild_bucket {
            if self.any_owner.initialized == Flag::Raised
                && self.any_owner.observe_token(source, observed) == Flag::Raised
            {
                tok_matched = TokenHitState::Matched;
            }
            let line_query = if self.state.any_bucket_line_exact == Flag::Raised {
                precheck_bucket::resolve_bucket_line_query(
                    &self.program.body.node_any_token_dispatch,
                    source,
                    tok.span.start,
                    &mut self.scratch.precheck_line_starts,
                )
            } else {
                LineNumberQuery::None
            };
            let mut dispatch_state = PrecheckDispatchState {
                clause_precheck: &self.scratch.tok_clause_precheck,
                clause_survived: &mut self.scratch.tok_clause_survived,
                tok_matched,
            };
            dispatch_state.dispatch_bucket(
                &self.program.body.node_any_token_dispatch,
                &tok_ctx,
                LiveChunkList::Precomputed(&self.scratch.precheck_live_any_chunks),
                line_query,
            );
            tok_matched = dispatch_state.tok_matched;
        }
        if tok_matched == TokenHitState::Matched {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Stream all buffered tokens tracking both immediate (`prev`) and significant (`prior`) adjacency.
    fn stream_all_with_adj(&mut self, source: SourceBytes<'_>) {
        let mut prev_any = PrevTokenKind::None;
        let mut prev_sig = PrevTokenKind::None;
        let prechecked = self.scratch.tok_precheck.0.len();
        for idx in 0..prechecked {
            let Some(&tok) = self.scratch.tok_precheck.0.get(idx) else {
                continue;
            };
            let adj = prev_any == PrevTokenKind::Kind(tok.kind)
                || (tok.significance == TokenSignificance::Significant
                    && prev_sig == PrevTokenKind::Kind(tok.kind));
            prev_any = PrevTokenKind::Kind(tok.kind);
            if tok.significance == TokenSignificance::Significant {
                prev_sig = PrevTokenKind::Kind(tok.kind);
            }
            if self.state.any_wildcard_precheck == Flag::Lowered {
                if self.state.precheck_mask[tok.kind] == Flag::Lowered {
                    continue;
                }
                if !adj && self.state.non_adj_precheck_mask[tok.kind] == Flag::Lowered {
                    continue;
                }
            }
            let observed = ObservedToken {
                tok,
                adjacent_same_kind: if adj { Flag::Raised } else { Flag::Lowered },
            };
            if self.precheck_one_token(observed, source) == Flag::Raised {
                self.scratch.active_tok_spans.push(tok.span);
            }
        }
    }

    /// Stream buffered significant tokens, dispatching only consecutive same-kind `prior` pairs.
    fn stream_prior_adj_only(&mut self, source: SourceBytes<'_>) {
        let mut prev_sig = PrevTokenKind::None;
        let prechecked = self.scratch.tok_precheck.0.len();
        for idx in 0..prechecked {
            let Some(&tok) = self.scratch.tok_precheck.0.get(idx) else {
                continue;
            };
            let adj = prev_sig == PrevTokenKind::Kind(tok.kind);
            prev_sig = PrevTokenKind::Kind(tok.kind);
            if !adj || self.state.prior_adj_mask[tok.kind] == Flag::Lowered {
                continue;
            }
            let observed = ObservedToken {
                tok,
                adjacent_same_kind: Flag::Raised,
            };
            if self.precheck_one_token(observed, source) == Flag::Raised {
                self.scratch.active_tok_spans.push(tok.span);
            }
        }
    }

    /// Stream pre-filtered non-adjacent tokens without adjacency tracking.
    fn stream_non_adj_only(&mut self, source: SourceBytes<'_>) {
        let prechecked = self.scratch.tok_precheck.0.len();
        for idx in 0..prechecked {
            let Some(&tok) = self.scratch.tok_precheck.0.get(idx) else {
                continue;
            };
            let observed = ObservedToken {
                tok,
                adjacent_same_kind: Flag::Lowered,
            };
            if self.precheck_one_token(observed, source) == Flag::Raised {
                self.scratch.active_tok_spans.push(tok.span);
            }
        }
    }

    /// Mark surviving owner-kind clauses across all touched buckets after streaming finishes.
    fn finish_owner_precheck(&mut self) {
        let owner_count = self.scratch.precheck_touched_owners.len();
        for idx in 0..owner_count {
            let Some(&tk) = self.scratch.precheck_touched_owners.get(idx) else {
                continue;
            };
            if let (Some(bucket), Some(&owner_state)) = (
                self.program.body.node_token_dispatch.get(tk.0),
                self.scratch.precheck_owner_by_kind.get(tk.0),
            ) {
                self.scratch
                    .mark_surviving_owner_clauses(bucket, self.program, owner_state);
            }
        }
        if self.any_owner.initialized == Flag::Raised {
            self.scratch.mark_surviving_owner_clauses(
                &self.program.body.node_any_token_dispatch,
                self.program,
                self.any_owner,
            );
        }
    }

    /// Compact `self.scratch.active_token_roots` to only surviving clauses and update `self.state`.
    fn compact_surviving_token_roots(&mut self) {
        let mut write_idx = 0_usize;
        let total = self.scratch.active_token_roots.len();
        for read_idx in 0..total {
            let Some(&cid) = self.scratch.active_token_roots.get(read_idx) else {
                continue;
            };
            let Some(clause) = self.program.body.clauses.get(cid.0) else {
                continue;
            };
            let TokenRootPresence::Token(meta) = &clause.token_root else {
                continue;
            };
            let survived =
                self.scratch.tok_clause_survived.get(cid.0).copied() == Some(Flag::Raised);
            if let Some(slot) = self.scratch.tok_clause_survived.get_mut(cid.0) {
                *slot = Flag::Lowered;
            }
            if let Some(slot) = self.scratch.tok_clause_precheck.get_mut(cid.0) {
                *slot = PrecheckState::Inactive;
            }
            if survived {
                self.state.check_tokens = Flag::Raised;
                self.record_owner_eligibility(meta);
                if meta.kinds.is_empty() {
                    self.state.tok_whole = Flag::Raised;
                } else {
                    self.add_prechecked_kinds(&meta.kinds);
                }
                if meta.whole_tokens == Flag::Raised {
                    self.state.tok_whole = Flag::Raised;
                }
                if let Some(slot) = self.scratch.active_token_roots.get_mut(write_idx) {
                    *slot = cid;
                }
                write_idx += 1;
            }
        }
        self.scratch.active_token_roots.truncate(write_idx);
        let retain_cap = ACTIVE_TOKEN_ROOTS_RETAIN_CAP.max(write_idx);
        if self.scratch.active_token_roots.capacity() > retain_cap {
            self.scratch.active_token_roots.shrink_to(retain_cap);
        }
    }

    /// Finalize sorted candidate spans and packed owner-kind words into the resulting `TokenRootPlan`.
    fn finish(self) -> TokenRootPlan {
        if self.scratch.active_tok_spans.is_empty() {
            self.scratch.has_exact_tok_spans = Flag::Lowered;
        } else {
            let strictly_sorted = self.scratch.active_tok_spans.windows(2).all(|pair| {
                matches!(
                    pair,
                    [lhs, rhs] if (lhs.start.0, lhs.end.0) < (rhs.start.0, rhs.end.0)
                )
            });
            if !strictly_sorted {
                self.scratch.sort_dedup_active_tok_spans();
            }
            self.scratch.has_exact_tok_spans = Flag::Raised;
        }
        let mut owner_mask = OwnerMaskBuilder {
            mask: EMPTY_KIND_MASK,
        };
        for (word_idx, word) in self.state.owner_kind_words.0.into_iter().enumerate() {
            if word != 0 {
                owner_mask.add_word(WordIndex(word_idx), RawBitMask(word));
            }
        }
        TokenRootPlan {
            check_tokens: self.state.check_tokens,
            selection: if self.state.tok_whole == Flag::Raised {
                TokenSelection::All
            } else {
                TokenSelection::Only(self.state.tok_mask)
            },
            owner_kind_mask: owner_mask.mask,
            all_owners_eligible: self.state.all_owners_eligible,
            has_flat_tokens: self.state.has_flat,
            flat_selection: if self.state.flat_whole == Flag::Raised {
                TokenSelection::All
            } else {
                TokenSelection::Only(self.state.flat_mask)
            },
        }
    }
}

impl<T: SyntaxTreeServicePort> TablePrepareCtx<'_, T> {
    /// Resolve matching token kinds for one admitted token-root clause against `self.tree`.
    fn register_token_root_clause(
        &mut self,
        state: &mut PlanState,
        program: &DirectProgram,
        token_masks: &TokenKindMasks,
        cid: ClauseId,
    ) {
        let idx = cid.0;
        let Some(clause) = program.body.clauses.get(idx) else {
            return;
        };
        let TokenRootPresence::Token(meta) = &clause.token_root else {
            return;
        };
        let admitted = self
            .scratch
            .admitted_bits
            .get(idx >> WORD_SHIFT)
            .is_some_and(|word| (word.0 & (1_u64 << (idx & WORD_MASK))) != 0);
        if !admitted {
            return;
        }
        let mut active = Flag::Lowered;
        let mut matched_mask = EMPTY_KIND_MASK;
        if meta.kinds.is_empty() {
            active = Flag::Raised;
        } else {
            let has_bulk = token_masks.availability == MaskAvailability::Supported;
            for &kind in &meta.kinds {
                let present = if meta.require_adjacent_same_kind != AdjacentSameKind::None {
                    if has_bulk {
                        token_masks.adjacent[kind]
                    } else {
                        self.tree.has_token_kind(kind)
                    }
                } else if has_bulk {
                    token_masks.present[kind]
                } else {
                    self.tree.has_token_kind(kind)
                };
                if present == Flag::Raised {
                    matched_mask.extend([kind]);
                    active = Flag::Raised;
                }
            }
        }
        if active == Flag::Raised {
            let mut builder = TokenPlanBuilder {
                scratch: self.scratch,
                program,
                state: *state,
                any_owner: empty_owner_precheck(),
            };
            builder.record_active_clause(cid, meta, matched_mask);
            *state = builder.state;
        }
    }

    /// Build the per-file `TokenRootPlan` and populate active token-root slices in `self.scratch`.
    pub(super) fn build_token_root_plan(
        &mut self,
        program: &DirectProgram,
        source: SourceBytes<'_>,
        token_masks: &TokenKindMasks,
    ) -> TokenRootPlan {
        {
            let scratch = &mut *self.scratch;
            scratch.active_token_roots.clear();
            scratch.active_flat_token_roots.clear();
            scratch.active_tok_spans.clear();
            if scratch.active_tok_spans.capacity() > TOK_PRECHECK_RETAIN_CAP {
                scratch.active_tok_spans.shrink_to(TOK_PRECHECK_RETAIN_CAP);
            }
            scratch.tok_precheck.0.clear();
            if scratch.tok_precheck.0.capacity() > TOK_PRECHECK_RETAIN_CAP {
                scratch.tok_precheck.0.shrink_to(TOK_PRECHECK_RETAIN_CAP);
            }
        }
        let mut state = empty_plan_state();
        if self.scratch.has_token_roots == Flag::Raised {
            let queried_masks;
            let masks = if token_masks.availability == MaskAvailability::Supported {
                token_masks
            } else {
                queried_masks = self.tree.token_kind_masks();
                &queried_masks
            };
            for &cid in &program.body.token_root_clauses {
                self.register_token_root_clause(&mut state, program, masks, cid);
            }
        }
        let tree = self.tree;
        let mut builder = TokenPlanBuilder {
            scratch: self.scratch,
            program,
            state,
            any_owner: empty_owner_precheck(),
        };
        if builder.scratch.has_token_roots == Flag::Raised
            && builder.state.any_precheck == Flag::Raised
        {
            builder.prepare_precheck_state();
            if builder.state.any_wildcard_precheck == Flag::Raised
                || builder.state.any_prev_adj == Flag::Raised
            {
                builder.scratch.tok_precheck.0.clear();
                tree.file_tokens(TokenSelection::All, &mut builder.scratch.tok_precheck);
                builder.stream_all_with_adj(source);
            } else if builder.state.any_prior_adj == Flag::Raised {
                builder.scratch.tok_precheck.0.clear();
                tree.file_tokens(
                    TokenSelection::SignificantOnly,
                    &mut builder.scratch.tok_precheck,
                );
                builder.stream_prior_adj_only(source);
                if builder.state.any_non_adj == Flag::Raised {
                    builder.scratch.tok_precheck.0.clear();
                    tree.file_tokens(
                        TokenSelection::Only(builder.state.non_adj_precheck_mask),
                        &mut builder.scratch.tok_precheck,
                    );
                    builder.stream_non_adj_only(source);
                }
            } else {
                builder.scratch.tok_precheck.0.clear();
                tree.file_tokens(
                    TokenSelection::Only(builder.state.non_adj_precheck_mask),
                    &mut builder.scratch.tok_precheck,
                );
                builder.stream_non_adj_only(source);
            }
            builder.finish_owner_precheck();
            builder.compact_surviving_token_roots();
        }
        builder.finish()
    }
}
