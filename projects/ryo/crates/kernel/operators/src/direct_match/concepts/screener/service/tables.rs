//! Per-file trie-liveness and kind-flag table preparation for `ScreenerService`.

use super::super::constants::{KF_ACTIVE, KF_CACHE_TOKS, KF_DESCEND};
use super::super::types::{
    DescendWordCount, ExcludeActivation, ExcludePlan, LexicalRootPlan, ProgramCacheId, RawBitMask,
    ScreenWorkerScratch, TableMerger, TablePrepareCtx, TokenRootKindMatch, TokenRootPlan,
    TokenScopeMode, TreeKindMasks, WordIndex,
};
use super::tables_screens;
use crate::direct_match::concepts::program_ir::constants::{
    SC_DESCEND_UNKNOWN, SC_HAS_TOKEN_ROOT, SC_NEEDS_ANCESTORS,
};
use crate::direct_match::concepts::program_ir::schema::{
    AdjacentSameKind, BaseAdmitState, ScreenedClauseDelta, TokenRootMeta, TokenRootPresence,
};
use crate::direct_match::concepts::vm_ir::schema::{
    BitWord, ClauseId, DESCEND_BITS_EMPTY, DescendBits, KindFlagBits, KindTokCount, SourceBytes,
    TRIE_EMPTY,
};
use crate::direct_match::schema::DirectProgram;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, FileSemanticSummary, KindMask, MaskAvailability, SEMANTIC_SUMMARY_EMPTY,
    TokenKindMasks, TokenSelection,
};
use ryo_language::{Flag, KindBits};

/// Minimum retained capacity floor for per-program scratch tables on a worker.
const TABLE_RETAIN_FLOOR: usize = 512;
/// Bit shift converting a word index into its base syntax kind / clause index.
const WORD_SHIFT: u32 = 6;
/// Bit mask extracting the lane offset inside one 64-bit word.
const WORD_MASK: usize = 63;
/// Number of known syntax kinds covered by `DescendBits` before the unknown tail.
const KNOWN_KIND_LIMIT: usize = 1024;
/// Minimum root-token clause count that triggers `KF_CACHE_TOKS`.
const CACHE_TOKS_THRESHOLD: u8 = 2;

/// Compute descend bits raised in `file_descend` that are not already pre-merged in `base_descend`.
#[inline]
fn compute_extra_descend(file_descend: &DescendBits, base_descend: &DescendBits) -> DescendBits {
    let mut extra = DESCEND_BITS_EMPTY;
    for ((dst, &file_word), &base_word) in
        extra.0.iter_mut().zip(&file_descend.0).zip(&base_descend.0)
    {
        *dst = file_word & !base_word;
    }
    extra
}

/// Test whether any kind in `kinds` is raised in `present`.
#[inline]
fn any_kind_in_mask(kinds: &[KindBits], present: KindMask) -> Flag {
    for &kind in kinds {
        if present[kind] == Flag::Raised {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

impl TableMerger<'_> {
    /// Set `KF_DESCEND` on `self.scratch.kind_flags` for every set bit in one 64-bit word.
    #[inline]
    fn mark_descend_word(&mut self, word_idx: WordIndex, bits: RawBitMask) {
        let base_kind = word_idx.0 << WORD_SHIFT;
        let mut rem = bits.0;
        while rem != 0 {
            let Ok(bit) = usize::try_from(rem.trailing_zeros()) else {
                break;
            };
            rem &= rem - 1;
            if let Some(kf) = self.scratch.kind_flags.get_mut(base_kind | bit) {
                kf.0 |= KF_DESCEND;
            }
        }
    }

    /// Apply one admitted `ScreenedClauseDelta` into `self.scratch.trie_live` and `self.scratch.kind_flags`.
    #[inline]
    fn apply_one_delta(&mut self, delta: &ScreenedClauseDelta) {
        if let Ok(tstart) = usize::try_from(delta.trie_start)
            && let Ok(tlen) = usize::try_from(delta.trie_len)
            && let Some(words) = self.base.delta_trie_words.get(tstart..tstart + tlen)
        {
            for &entry in words {
                if let Ok(word_idx) = usize::try_from(entry.word)
                    && let Some(word) = self.scratch.trie_live.get_mut(word_idx)
                {
                    word.0 |= entry.mask;
                }
            }
        }
        if let Ok(kstart) = usize::try_from(delta.kind_start)
            && let Some(kinds) = self
                .base
                .delta_kinds
                .get(kstart..kstart + usize::from(delta.kind_len))
        {
            for &k16 in kinds {
                let kidx = usize::from(k16);
                if let Some(flag) = self.scratch.kind_flags.get_mut(kidx) {
                    flag.0 |= KF_ACTIVE;
                }
                if delta.root_needs_tokens == Flag::Raised
                    && let Some(count) = self.scratch.kind_tok_scratch.get_mut(kidx)
                {
                    count.0 = count.0.saturating_add(1);
                }
                let count_ge_two = self
                    .scratch
                    .kind_tok_scratch
                    .get(kidx)
                    .is_some_and(|count| count.0 >= u16::from(CACHE_TOKS_THRESHOLD));
                if (delta.reuses_root_tokens == Flag::Raised || count_ge_two)
                    && let Some(flag) = self.scratch.kind_flags.get_mut(kidx)
                {
                    flag.0 |= KF_CACHE_TOKS;
                }
            }
        }
    }

    /// Merge all `self.scratch.file_descend` bits into `self.scratch.kind_flags` (used by Phase-2 exclude).
    #[inline]
    fn merge_all_descend_flags(&mut self) {
        let words = self.scratch.file_descend.0;
        for (word_idx, word) in words.into_iter().enumerate() {
            if word != 0 {
                self.mark_descend_word(WordIndex(word_idx), RawBitMask(word));
            }
        }
        if self.scratch.descend_unknown == Flag::Raised
            && let Some(tail) = self.scratch.kind_flags.get_mut(KNOWN_KIND_LIMIT..)
        {
            for kf in tail {
                kf.0 |= KF_DESCEND;
            }
        }
    }

    /// Merge only extra descend bits beyond `self.base.descend_bits` into `self.scratch.kind_flags`.
    #[inline]
    fn merge_extra_descend_flags(&mut self, extra_descend: &DescendBits) {
        for (word_idx, &word) in extra_descend.0.iter().enumerate() {
            if word != 0 {
                self.mark_descend_word(WordIndex(word_idx), RawBitMask(word));
            }
        }
        if self.scratch.descend_unknown == Flag::Raised
            && self.base.descend_unknown == Flag::Lowered
            && let Some(tail) = self.scratch.kind_flags.get_mut(KNOWN_KIND_LIMIT..)
        {
            for kf in tail {
                kf.0 |= KF_DESCEND;
            }
        }
    }

    /// Apply all live screened emit deltas set in one 64-bit word.
    #[inline]
    fn apply_screened_delta_word(&mut self, word_idx: WordIndex, live: RawBitMask) {
        let base_cid = word_idx.0 << WORD_SHIFT;
        let mut rem = live.0;
        while rem != 0 {
            let Ok(bit) = usize::try_from(rem.trailing_zeros()) else {
                break;
            };
            rem &= rem - 1;
            let cid_idx = base_cid | bit;
            if let Some(&slot) = self.base.screened_delta_slot.get(cid_idx)
                && let Some(delta) = self.base.screened_deltas.get(usize::from(slot))
            {
                self.apply_one_delta(delta);
            }
        }
    }

    /// Check whether `trie_live`, `kind_flags`, and `effective_kind_trie` from the previous file are an exact cache hit.
    #[inline]
    fn emit_tables_cache_hit(&self, extra_descend: &DescendBits) -> Flag {
        if self.scratch.cached_tables_program.0 != self.base.program_id
            || self.scratch.cached_descend_unknown != self.scratch.descend_unknown
            || self.scratch.cached_extra_descend.0 != extra_descend.0
            || self.scratch.cached_delta_words.len() != self.base.screened_delta_bits.len()
        {
            return Flag::Lowered;
        }
        for (word_idx, (&delta_mask, &cached_word)) in self
            .base
            .screened_delta_bits
            .iter()
            .zip(&self.scratch.cached_delta_words)
            .enumerate()
        {
            let cur_live = match self.scratch.admitted_bits.get(word_idx) {
                Some(word) => word.0 & delta_mask,
                None => 0_u64,
            };
            if cur_live != cached_word.0 {
                return Flag::Lowered;
            }
        }
        Flag::Raised
    }

    /// Rebuild `trie_live`, `kind_flags`, and `effective_kind_trie` from `self.base` + active deltas and update cache key.
    fn rebuild_emit_tables(&mut self, extra_descend: &DescendBits, program: &DirectProgram) {
        let trie_cap = TABLE_RETAIN_FLOOR.max(self.base.trie_live.len());
        self.scratch.trie_live.clear();
        if self.scratch.trie_live.capacity() > trie_cap.saturating_mul(2) {
            self.scratch.trie_live.shrink_to(trie_cap);
        }
        self.scratch
            .trie_live
            .extend_from_slice(&self.base.trie_live);
        let kind_cap = TABLE_RETAIN_FLOOR.max(self.base.kind_flags.len());
        self.scratch.kind_flags.clear();
        if self.scratch.kind_flags.capacity() > kind_cap.saturating_mul(2) {
            self.scratch.kind_flags.shrink_to(kind_cap);
        }
        self.scratch
            .kind_flags
            .extend_from_slice(&self.base.kind_flags);
        let tok_cap = TABLE_RETAIN_FLOOR.max(self.base.kind_tok_counts.len());
        self.scratch.kind_tok_scratch.clear();
        if self.scratch.kind_tok_scratch.capacity() > tok_cap.saturating_mul(2) {
            self.scratch.kind_tok_scratch.shrink_to(tok_cap);
        }
        self.scratch
            .kind_tok_scratch
            .extend_from_slice(&self.base.kind_tok_counts);
        let delta_words_len = self.base.screened_delta_bits.len();
        let delta_cap = TABLE_RETAIN_FLOOR.max(delta_words_len);
        self.scratch.cached_delta_words.clear();
        if self.scratch.cached_delta_words.capacity() > delta_cap.saturating_mul(2) {
            self.scratch.cached_delta_words.shrink_to(delta_cap);
        }
        self.scratch.cached_delta_words.reserve(delta_words_len);
        for (word_idx, &delta_mask) in self.base.screened_delta_bits.iter().enumerate() {
            let live = match self.scratch.admitted_bits.get(word_idx) {
                Some(word) => word.0 & delta_mask,
                None => 0_u64,
            };
            self.scratch.cached_delta_words.push(BitWord(live));
            if live != 0 {
                self.apply_screened_delta_word(WordIndex(word_idx), RawBitMask(live));
            }
        }
        self.merge_extra_descend_flags(extra_descend);
        self.scratch
            .rebuild_effective_kind_trie(&program.body.trie_arena, &program.body.kind_tries);
        self.scratch.cached_extra_descend = *extra_descend;
        self.scratch.cached_descend_unknown = self.scratch.descend_unknown;
        self.scratch.cached_tables_program = ProgramCacheId(self.base.program_id);
    }
}

impl ScreenWorkerScratch {
    /// Recompute `file_descend`, `descend_unknown`, `has_token_roots`, and `file_needs_ancestors`
    /// strictly from surviving admitted clauses after `semantic_summary()` deactivates one or more clauses.
    fn recompute_surviving_file_flags(&mut self, base: &BaseAdmitState) {
        self.file_descend = base.descend_bits;
        self.descend_unknown = base.descend_unknown;
        self.has_token_roots = base.has_token_roots;
        self.file_needs_ancestors = base.needs_ancestors;
        let descend_words = DescendWordCount(base.descend_words);
        for meta in &base.emit_screened_meta {
            let cidx = usize::from(meta.cid);
            if self.admitted.get(cidx) != Some(&Flag::Raised) {
                continue;
            }
            if let Some(pool_bits) = base.descend_pool.get(usize::from(meta.descend_idx)) {
                self.or_file_descend(pool_bits, descend_words);
            }
            if (meta.flags & SC_DESCEND_UNKNOWN) != 0 {
                self.descend_unknown = Flag::Raised;
            }
            if (meta.flags & SC_HAS_TOKEN_ROOT) != 0 {
                self.has_token_roots = Flag::Raised;
            }
            if (meta.flags & SC_NEEDS_ANCESTORS) != 0 {
                self.file_needs_ancestors = Flag::Raised;
            }
        }
    }

    /// Test whether clause `cid` is set in `admitted_bits`.
    #[inline]
    pub(super) fn bit_is_set(&self, cid: ClauseId) -> Flag {
        if self
            .admitted_bits
            .get(cid.0 >> 6_u32)
            .is_some_and(|word| (word.0 & (1_u64 << (cid.0 & 63_usize))) != 0)
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Prepare lexical-only token screening and flat token selection from resolved `token_masks`.
    pub(super) fn prepare_lexical_with_masks(
        &mut self,
        program: &DirectProgram,
        source: SourceBytes<'_>,
        token_masks: TokenKindMasks,
    ) -> LexicalRootPlan {
        self.apply_lexical_token_screens_with_masks(program, token_masks);
        self.active_token_roots.clear();
        self.active_token_roots.shrink_to(TABLE_RETAIN_FLOOR);
        self.active_flat_token_roots.clear();
        self.active_flat_token_roots.shrink_to(TABLE_RETAIN_FLOOR);
        self.last_semantic_summary = FileSemanticSummary::Unsupported;
        let empty_source_no_tokens = source.0.is_empty() && token_masks.present == KindMask::EMPTY;
        let mut flat_scope = TokenScopeMode::OnlyMasked;
        let mut flat_mask = KindMask::EMPTY;
        let mut direct_scope = TokenScopeMode::OnlyMasked;
        let mut direct_mask = KindMask::EMPTY;
        if !empty_source_no_tokens {
            for &cid in &program.body.token_root_clauses {
                if self.admitted.get(cid.0) != Some(&Flag::Raised) {
                    continue;
                }
                let Some(clause) = program.body.clauses.get(cid.0) else {
                    continue;
                };
                if program
                    .body
                    .syntax_independent_rules
                    .get(clause.rule.0)
                    .copied()
                    != Some(Flag::Raised)
                {
                    continue;
                }
                let TokenRootPresence::Token(tr) = &clause.token_root else {
                    continue;
                };
                let (target_scope, target_mask, target_list) = if tr.flat_scope == Flag::Raised {
                    (
                        &mut flat_scope,
                        &mut flat_mask,
                        &mut self.active_flat_token_roots,
                    )
                } else {
                    (
                        &mut direct_scope,
                        &mut direct_mask,
                        &mut self.active_token_roots,
                    )
                };
                if tr.kinds.is_empty() {
                    *target_scope = TokenScopeMode::AllTokens;
                    target_list.push(cid);
                } else if any_kind_in_mask(&tr.kinds, token_masks.present) == Flag::Raised {
                    target_mask.extend(tr.kinds.iter().copied());
                    target_list.push(cid);
                }
            }
        }
        let flat_selection = match flat_scope {
            TokenScopeMode::AllTokens => TokenSelection::All,
            TokenScopeMode::OnlyMasked => TokenSelection::Only(flat_mask),
        };
        let direct_selection = match direct_scope {
            TokenScopeMode::AllTokens => TokenSelection::All,
            TokenScopeMode::OnlyMasked => TokenSelection::Only(direct_mask),
        };
        self.finalize_lexical_plan(flat_selection, direct_selection)
    }

    /// Package accumulated lexical token-root selection masks into `LexicalRootPlan`.
    fn finalize_lexical_plan(
        &mut self,
        flat_selection: TokenSelection,
        direct_selection: TokenSelection,
    ) -> LexicalRootPlan {
        let has_flat_tokens = if self.active_flat_token_roots.is_empty() {
            Flag::Lowered
        } else {
            Flag::Raised
        };
        let has_direct_tokens = if self.active_token_roots.is_empty() {
            Flag::Lowered
        } else {
            Flag::Raised
        };
        self.has_any_active_clauses = if self.admitted_bits.iter().any(|word| word.0 != 0) {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        LexicalRootPlan {
            has_flat_tokens,
            flat_selection,
            has_direct_tokens,
            direct_selection,
        }
    }
}

impl<T: SyntaxTreeServicePort> TablePrepareCtx<'_, T> {
    /// Snapshot node-only kind masks from `self.tree` for Phase-2 exclude filtering.
    fn collect_exclude_node_masks(&self) -> TreeKindMasks {
        let (check_nodes, absent_nodes) = match self.tree.absent_node_mask() {
            AbsentNodeMask::Supported(mask) => (Flag::Raised, mask),
            AbsentNodeMask::Unsupported => (Flag::Lowered, KindMask::EMPTY),
        };
        TreeKindMasks {
            check_nodes,
            absent_nodes,
            check_tokens: Flag::Lowered,
            has_token_mask: Flag::Lowered,
            present_tokens: KindMask::EMPTY,
            adjacent_tokens: KindMask::EMPTY,
        }
    }

    /// Snapshot node and token kind masks from `self.tree` for Phase-2 exclude filtering.
    fn collect_exclude_all_masks(&self) -> TreeKindMasks {
        let (check_nodes, absent_nodes) = match self.tree.absent_node_mask() {
            AbsentNodeMask::Supported(mask) => (Flag::Raised, mask),
            AbsentNodeMask::Unsupported => (Flag::Lowered, KindMask::EMPTY),
        };
        let token_masks = self.tree.token_kind_masks();
        let has_token_mask = match token_masks.availability {
            MaskAvailability::Supported => Flag::Raised,
            MaskAvailability::Unsupported => Flag::Lowered,
        };
        TreeKindMasks {
            check_nodes,
            absent_nodes,
            check_tokens: Flag::Raised,
            has_token_mask,
            present_tokens: token_masks.present,
            adjacent_tokens: token_masks.adjacent,
        }
    }

    /// Resolve the matched token-kind mask for one token-root clause against `masks` and `self.tree`.
    fn match_token_root_kinds(
        &self,
        meta: &TokenRootMeta,
        masks: &TokenKindMasks,
    ) -> TokenRootKindMatch {
        if meta.kinds.is_empty() {
            return TokenRootKindMatch::Matched(KindMask::EMPTY);
        }
        let has_bulk = masks.availability == MaskAvailability::Supported;
        let require_adj = meta.require_adjacent_same_kind != AdjacentSameKind::None;
        let mut active = Flag::Lowered;
        let mut matched_mask = KindMask::EMPTY;
        for &kind in &meta.kinds {
            let present = if has_bulk {
                if require_adj {
                    masks.adjacent[kind]
                } else {
                    masks.present[kind]
                }
            } else {
                self.tree.has_token_kind(kind)
            };
            if present == Flag::Raised {
                matched_mask.extend([kind]);
                active = Flag::Raised;
            }
        }
        if active == Flag::Raised {
            TokenRootKindMatch::Matched(matched_mask)
        } else {
            TokenRootKindMatch::Absent
        }
    }

    /// Build the per-file `TokenRootPlan` strictly from kind masks without scanning `file_tokens`.
    fn build_token_root_plan(
        &mut self,
        program: &DirectProgram,
        token_masks: &TokenKindMasks,
    ) -> TokenRootPlan {
        self.scratch.active_token_roots.clear();
        if self.scratch.active_token_roots.capacity() > TABLE_RETAIN_FLOOR {
            self.scratch
                .active_token_roots
                .shrink_to(TABLE_RETAIN_FLOOR);
        }
        self.scratch.active_flat_token_roots.clear();
        if self.scratch.active_flat_token_roots.capacity() > TABLE_RETAIN_FLOOR {
            self.scratch
                .active_flat_token_roots
                .shrink_to(TABLE_RETAIN_FLOOR);
        }
        let mut check_tokens = Flag::Lowered;
        let mut tok_mask = KindMask::EMPTY;
        let mut tok_whole = Flag::Lowered;
        let mut owner_kind_mask = KindMask::EMPTY;
        let mut all_owners_eligible = Flag::Lowered;
        let mut needs_anc_mask = Flag::Lowered;
        let mut has_flat_tokens = Flag::Lowered;
        let mut flat_mask = KindMask::EMPTY;
        let mut flat_whole = Flag::Lowered;
        if self.scratch.has_token_roots == Flag::Raised {
            let queried_masks;
            let masks = if token_masks.availability == MaskAvailability::Supported {
                token_masks
            } else {
                queried_masks = self.tree.token_kind_masks();
                &queried_masks
            };
            for &cid in &program.body.token_root_clauses {
                if self.scratch.bit_is_set(cid) == Flag::Lowered {
                    continue;
                }
                let Some(clause) = program.body.clauses.get(cid.0) else {
                    continue;
                };
                let TokenRootPresence::Token(meta) = &clause.token_root else {
                    continue;
                };
                let TokenRootKindMatch::Matched(matched_mask) =
                    self.match_token_root_kinds(meta, masks)
                else {
                    continue;
                };
                if meta.flat_scope == Flag::Raised {
                    has_flat_tokens = Flag::Raised;
                    if meta.kinds.is_empty() {
                        flat_whole = Flag::Raised;
                    } else {
                        flat_mask = tables_screens::union_kind_masks(flat_mask, matched_mask);
                    }
                    self.scratch.active_flat_token_roots.push(cid);
                } else {
                    check_tokens = Flag::Raised;
                    if meta.has_owner_kinds == Flag::Lowered {
                        all_owners_eligible = Flag::Raised;
                    } else {
                        owner_kind_mask =
                            tables_screens::union_kind_masks(owner_kind_mask, *meta.owner_kinds);
                    }
                    if meta.has_req_anc == Flag::Raised || meta.has_req_proper_anc == Flag::Raised {
                        needs_anc_mask = Flag::Raised;
                    }
                    if meta.kinds.is_empty() || meta.whole_tokens == Flag::Raised {
                        tok_whole = Flag::Raised;
                    } else {
                        tok_mask = tables_screens::union_kind_masks(tok_mask, matched_mask);
                    }
                    self.scratch.active_token_roots.push(cid);
                }
            }
        }
        TokenRootPlan {
            check_tokens,
            selection: if tok_whole == Flag::Raised {
                TokenSelection::All
            } else {
                TokenSelection::Only(tok_mask)
            },
            owner_kind_mask,
            all_owners_eligible,
            needs_anc_mask,
            has_flat_tokens,
            flat_selection: if flat_whole == Flag::Raised {
                TokenSelection::All
            } else {
                TokenSelection::Only(flat_mask)
            },
        }
    }

    /// Populate Phase-1 active screening tables, semantic pruning, and token-root plan.
    pub(super) fn prepare_emit_tables_session(&mut self, program: &DirectProgram) -> TokenRootPlan {
        self.apply_node_tree_screens(program);
        let token_masks = self.apply_token_tree_screens(program);
        let sem_pruned = self.apply_semantic_summary_screens(program);
        if sem_pruned == Flag::Raised {
            self.scratch
                .recompute_surviving_file_flags(&program.body.base_admit);
        }
        let any_active = if self.scratch.admitted_bits.iter().any(|word| word.0 != 0) {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        self.scratch.has_any_active_clauses = any_active;
        if any_active == Flag::Lowered {
            let scratch = &mut *self.scratch;
            scratch.cached_tables_program = ProgramCacheId(0);
            scratch.trie_live.fill(BitWord(0));
            scratch.kind_flags.fill(KindFlagBits(0));
            scratch.effective_kind_trie.fill(TRIE_EMPTY);
            scratch.active_token_roots.clear();
            scratch.active_flat_token_roots.clear();
            return TokenRootPlan {
                check_tokens: Flag::Lowered,
                selection: TokenSelection::Only(KindMask::EMPTY),
                owner_kind_mask: KindMask::EMPTY,
                all_owners_eligible: Flag::Lowered,
                needs_anc_mask: Flag::Lowered,
                has_flat_tokens: Flag::Lowered,
                flat_selection: TokenSelection::Only(KindMask::EMPTY),
            };
        }
        let token_plan = self.build_token_root_plan(program, &token_masks);
        let base = &program.body.base_admit;
        let scratch = &mut *self.scratch;
        let extra_descend = compute_extra_descend(&scratch.file_descend, &base.descend_bits);
        let mut merger = TableMerger { scratch, base };
        if merger.emit_tables_cache_hit(&extra_descend) == Flag::Lowered {
            merger.rebuild_emit_tables(&extra_descend, program);
        }
        token_plan
    }

    /// Populate targeted Phase-2 tables strictly for admitted `exclude` clauses of rules that hit.
    pub(super) fn prepare_exclude_tables_session(
        &mut self,
        program: &DirectProgram,
    ) -> ExcludePlan {
        let base = &program.body.base_admit;
        let tree_masks = if self.scratch.needs_tokens == Flag::Raised {
            self.collect_exclude_all_masks()
        } else {
            self.collect_exclude_node_masks()
        };
        let activation = self.mark_active_exclude_clauses(program, &tree_masks);
        if activation.any == Flag::Lowered {
            let scratch = &mut *self.scratch;
            scratch.has_exclude_hit_spans = Flag::Lowered;
            scratch.has_exclude_rule_hits = Flag::Lowered;
            return ExcludePlan::Inactive;
        }
        {
            let scratch = &mut *self.scratch;
            scratch.has_exclude_rule_hits = if scratch.exclude_spans_exact == Flag::Raised
                && !scratch.exclude_rule_hits.is_empty()
            {
                Flag::Raised
            } else {
                Flag::Lowered
            };
            scratch.has_exclude_hit_spans = if activation.all_exclude_in_root == Flag::Raised
                && scratch.has_exclude_rule_hits == Flag::Raised
            {
                Flag::Raised
            } else {
                Flag::Lowered
            };
            scratch.cached_tables_program = ProgramCacheId(0);
            scratch.trie_live.fill(BitWord(0));
            scratch.kind_flags.fill(KindFlagBits(0));
            scratch.kind_tok_scratch.fill(KindTokCount(0));
            let mut merger = TableMerger { scratch, base };
            for delta in &base.exclude_deltas {
                if merger.scratch.bit_is_set(delta.clause) == Flag::Raised {
                    merger.apply_one_delta(delta);
                }
            }
            merger.merge_all_descend_flags();
            scratch.rebuild_effective_kind_trie(
                &program.body.trie_arena,
                &program.body.exclude_kind_tries,
            );
        }
        let exclude_token_masks = if tree_masks.has_token_mask == Flag::Raised {
            TokenKindMasks::supported(tree_masks.present_tokens, tree_masks.adjacent_tokens)
        } else {
            TokenKindMasks::UNSUPPORTED
        };
        let token_plan = self.build_token_root_plan(program, &exclude_token_masks);
        ExcludePlan::Active(Box::new(token_plan))
    }

    /// Filter Phase-2 exclude clauses by hit rules, semantic summary, and tree kind presence.
    fn mark_active_exclude_clauses(
        &mut self,
        program: &DirectProgram,
        tree_masks: &TreeKindMasks,
    ) -> ExcludeActivation {
        let base = &program.body.base_admit;
        let descend_words = DescendWordCount(base.descend_words);
        let mut sem_summary = self.scratch.last_semantic_summary;
        let mut sem_queried = if matches!(sem_summary, FileSemanticSummary::Supported(_)) {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        {
            let scratch = &mut *self.scratch;
            scratch.admitted_bits.fill(BitWord(0));
            scratch.file_descend = DESCEND_BITS_EMPTY;
            scratch.descend_unknown = Flag::Lowered;
            scratch.has_token_roots = Flag::Lowered;
            scratch.file_needs_ancestors = Flag::Lowered;
        }
        let mut all_exclude_in_root = Flag::Raised;
        let mut any = Flag::Lowered;
        for delta in &base.exclude_deltas {
            let cid = delta.clause;
            if self.scratch.admitted.get(cid.0) != Some(&Flag::Raised) {
                continue;
            }
            let Some(clause) = program.body.clauses.get(cid.0) else {
                continue;
            };
            if self.scratch.hit_rules.get(clause.rule.0).copied() != Some(Flag::Raised) {
                continue;
            }
            if clause.required_semantic != SEMANTIC_SUMMARY_EMPTY {
                if sem_queried == Flag::Lowered {
                    sem_summary = self.tree.semantic_summary();
                    sem_queried = Flag::Raised;
                }
                if self.summary_rejects_clause(sem_summary, clause.required_semantic)
                    == Flag::Raised
                {
                    continue;
                }
            }
            if (tree_masks.check_nodes == Flag::Raised || tree_masks.check_tokens == Flag::Raised)
                && self.clause_passes_tree_kinds(clause, tree_masks) == Flag::Lowered
            {
                continue;
            }
            any = Flag::Raised;
            if clause.exclude_in_root == Flag::Lowered {
                all_exclude_in_root = Flag::Lowered;
            }
            let scratch = &mut *self.scratch;
            if let Some(word) = scratch.admitted_bits.get_mut(cid.0 >> WORD_SHIFT) {
                word.0 |= 1_u64 << (cid.0 & WORD_MASK);
            }
            scratch.or_file_descend(&clause.descend_bits, descend_words);
            if clause.descend_unknown == Flag::Raised {
                scratch.descend_unknown = Flag::Raised;
            }
            if matches!(clause.token_root, TokenRootPresence::Token(_)) {
                scratch.has_token_roots = Flag::Raised;
            }
            if clause.needs_ancestors == Flag::Raised {
                scratch.file_needs_ancestors = Flag::Raised;
            }
        }
        ExcludeActivation {
            any,
            all_exclude_in_root,
        }
    }
}
