//! Unified per-file trie-liveness, kind-flag, and token-plan preparation for `ScreenerService`.

use super::super::constants::{KF_ACTIVE, KF_CACHE_TOKS, KF_DESCEND};
use super::super::types::{
    DescendWordCount, ExcludeActivation, ExcludePlan, LexicalRootPlan, ProgramCacheId, RawBitMask,
    ScreenWorkerScratch, TablePhase, TablePrepareCtx, TokenRootKindMatch, TokenRootPlan,
    TokenScopeMode, TreeKindMasks, WordIndex,
};
use super::tables_screens;
use crate::direct_match::concepts::program_ir::constants::{
    SC_DESCEND_UNKNOWN, SC_HAS_TOKEN_ROOT, SC_NEEDS_ANCESTORS,
};
use crate::direct_match::concepts::program_ir::schema::{
    AdjacentSameKind, BaseAdmitState, ClauseActivation, TokenRootMeta, TokenRootPresence,
};
use crate::direct_match::concepts::vm_ir::schema::{
    BitWord, ClauseId, DESCEND_BITS_EMPTY, KindFlagBits, KindTokCount, SourceBytes, TRIE_EMPTY,
    TrieId,
};
use crate::direct_match::concepts::vm_trie::schema::{ClauseSet, KindLut, TextTrie};
use crate::direct_match::schema::DirectProgram;
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, FileSemanticSummary, KindMask, MaskAvailability, SEMANTIC_SUMMARY_EMPTY,
    TokenKindMasks, TokenSelection,
};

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

impl ScreenWorkerScratch {
    /// Test whether a trie node has any admitted clause reachable in `trie_live`.
    #[inline]
    pub(super) fn trie_is_live(&self, id: TrieId) -> Flag {
        if id.0 == TRIE_EMPTY.0 {
            return Flag::Lowered;
        }
        let Ok(idx) = usize::try_from(id.0) else {
            return Flag::Lowered;
        };
        let Some(word) = self.trie_live.get(idx >> WORD_SHIFT) else {
            return Flag::Lowered;
        };
        if (word.0 & (1_u64 << (idx & WORD_MASK))) != 0 {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Test whether at least one clause in `set` is set in `admitted_bits`.
    #[inline]
    pub(super) fn clause_set_is_live(&self, set: &ClauseSet) -> Flag {
        if set.mask0 == 0 {
            return Flag::Lowered;
        }
        if self
            .admitted_bits
            .get(usize::from(set.word0))
            .is_some_and(|word| (word.0 & set.mask0) != 0)
        {
            return Flag::Raised;
        }
        for &(word_idx, mask) in &set.extra {
            if self
                .admitted_bits
                .get(usize::from(word_idx))
                .is_some_and(|word| (word.0 & mask) != 0)
            {
                return Flag::Raised;
            }
        }
        Flag::Lowered
    }

    /// Return `Flag::Raised` iff every non-wildcard branch of `lut` is dead for this file.
    #[inline]
    pub(super) fn kind_lut_all_dead(&self, lut: &KindLut) -> Flag {
        let dead = match lut {
            KindLut::Empty => true,
            KindLut::One(_, id0) => self.trie_is_live(*id0) == Flag::Lowered,
            KindLut::Two(_, id0, _, id1) => {
                self.trie_is_live(*id0) == Flag::Lowered && self.trie_is_live(*id1) == Flag::Lowered
            }
            KindLut::Table(table) => {
                self.clause_set_is_live(&table.branch_clauses) == Flag::Lowered
            }
        };
        if dead { Flag::Raised } else { Flag::Lowered }
    }

    /// Return `Flag::Raised` iff every constrained branch of `trie` is dead for this file.
    #[inline]
    pub(super) fn text_trie_all_dead(&self, trie: &TextTrie) -> Flag {
        match trie {
            TextTrie::Empty => Flag::Raised,
            TextTrie::One { id, .. } => {
                if self.trie_is_live(*id) == Flag::Lowered {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            }
            TextTrie::Small(detail) => {
                for entry in &detail.entries {
                    if self.trie_is_live(entry.id) == Flag::Raised {
                        return Flag::Lowered;
                    }
                }
                Flag::Raised
            }
            TextTrie::Hash(detail) => {
                if self.clause_set_is_live(&detail.branch_clauses) == Flag::Lowered {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            }
        }
    }

    /// Return `Flag::Raised` iff every `TrieId` in `table` is dead for this file.
    #[inline]
    pub(super) fn trie_slice_all_dead(&self, table: &[TrieId]) -> Flag {
        for &id in table {
            if self.trie_is_live(id) == Flag::Raised {
                return Flag::Lowered;
            }
        }
        Flag::Raised
    }

    /// Test whether clause `cid` is set in `admitted_bits`.
    #[inline]
    pub(super) fn bit_is_set(&self, cid: ClauseId) -> Flag {
        if self
            .admitted_bits
            .get(cid.0 >> WORD_SHIFT)
            .is_some_and(|word| (word.0 & (1_u64 << (cid.0 & WORD_MASK))) != 0)
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Set `KF_DESCEND` on `self.kind_flags` for every set bit in one 64-bit word.
    #[inline]
    fn mark_descend_word(&mut self, word_idx: WordIndex, bits: RawBitMask) {
        let base_kind = word_idx.0 << WORD_SHIFT;
        let mut rem = bits.0;
        while rem != 0 {
            let Ok(bit) = usize::try_from(rem.trailing_zeros()) else {
                break;
            };
            rem &= rem - 1;
            if let Some(kf) = self.kind_flags.get_mut(base_kind | bit) {
                kf.0 |= KF_DESCEND;
            }
        }
    }

    /// Apply one admitted `ClauseActivation` into `trie_live`, `kind_flags`, and `file_descend`.
    #[inline]
    fn apply_activation(&mut self, base: &BaseAdmitState, act: &ClauseActivation) {
        let descend_words = DescendWordCount(base.descend_words);
        if let Some(pool_bits) = base.descend_pool.get(usize::from(act.descend_idx)) {
            self.or_file_descend(pool_bits, descend_words);
        }
        if (act.flags & SC_DESCEND_UNKNOWN) != 0 {
            self.descend_unknown = Flag::Raised;
        }
        if (act.flags & SC_HAS_TOKEN_ROOT) != 0 {
            self.has_token_roots = Flag::Raised;
        }
        if (act.flags & SC_NEEDS_ANCESTORS) != 0 {
            self.file_needs_ancestors = Flag::Raised;
        }
        if let Ok(tstart) = usize::try_from(act.trie_start)
            && let Ok(tlen) = usize::try_from(act.trie_len)
            && let Some(words) = base.delta_trie_words.get(tstart..tstart + tlen)
        {
            for &entry in words {
                if let Ok(word_idx) = usize::try_from(entry.word)
                    && let Some(word) = self.trie_live.get_mut(word_idx)
                {
                    word.0 |= entry.mask;
                }
            }
        }
        if let Ok(kstart) = usize::try_from(act.kind_start)
            && let Some(kinds) = base
                .delta_kinds
                .get(kstart..kstart + usize::from(act.kind_len))
        {
            for &k16 in kinds {
                let kidx = usize::from(k16);
                if let Some(flag) = self.kind_flags.get_mut(kidx) {
                    flag.0 |= KF_ACTIVE;
                }
                if act.root_needs_tokens == Flag::Raised
                    && let Some(count) = self.kind_tok_scratch.get_mut(kidx)
                {
                    count.0 = count.0.saturating_add(1);
                }
                let count_ge_two = self
                    .kind_tok_scratch
                    .get(kidx)
                    .is_some_and(|count| count.0 >= u16::from(CACHE_TOKS_THRESHOLD));
                if (act.reuses_root_tokens == Flag::Raised || count_ge_two)
                    && let Some(flag) = self.kind_flags.get_mut(kidx)
                {
                    flag.0 |= KF_CACHE_TOKS;
                }
            }
        }
    }

    /// Apply all live clause activations set in one 64-bit word.
    #[inline]
    fn apply_activation_word(
        &mut self,
        base: &BaseAdmitState,
        word_idx: WordIndex,
        live: RawBitMask,
    ) {
        let base_cid = word_idx.0 << WORD_SHIFT;
        let mut rem = live.0;
        while rem != 0 {
            let Ok(bit) = usize::try_from(rem.trailing_zeros()) else {
                break;
            };
            rem &= rem - 1;
            if let Some(act) = base.activations.get(base_cid | bit) {
                self.apply_activation(base, act);
            }
        }
    }

    /// Ensure `trie_live`, `kind_flags`, `effective_kind_trie`, and post-parse flags match `(program_id, phase, admitted_bits)`.
    fn ensure_tables_built(&mut self, program: &DirectProgram, phase: TablePhase) {
        let base = &program.body.base_admit;
        if self.cached_program_id.0 == base.program_id
            && self.cached_phase == phase
            && self.cached_admitted_bits == self.admitted_bits
        {
            self.file_descend = self.cached_file_descend;
            self.descend_unknown = self.cached_descend_unknown;
            self.has_token_roots = self.cached_has_token_roots;
            self.file_needs_ancestors = self.cached_needs_ancestors;
            return;
        }
        let trie_words = base.trie_word_count.0;
        let trie_cap = TABLE_RETAIN_FLOOR.max(trie_words);
        self.trie_live.clear();
        if self.trie_live.capacity() > trie_cap.saturating_mul(2) {
            self.trie_live.shrink_to(trie_cap);
        }
        let kind_count = base.kind_count.0;
        let kind_cap = TABLE_RETAIN_FLOOR.max(kind_count);
        self.kind_flags.clear();
        if self.kind_flags.capacity() > kind_cap.saturating_mul(2) {
            self.kind_flags.shrink_to(kind_cap);
        }
        self.kind_tok_scratch.clear();
        if self.kind_tok_scratch.capacity() > kind_cap.saturating_mul(2) {
            self.kind_tok_scratch.shrink_to(kind_cap);
        }
        let use_always_base = phase == TablePhase::Emit;
        if use_always_base {
            self.trie_live.extend_from_slice(&base.always_trie_live);
            self.kind_flags.extend_from_slice(&base.always_kind_flags);
            self.kind_tok_scratch
                .extend_from_slice(&base.always_kind_tok_counts);
            self.file_descend = base.always_file_descend;
            let af = base.always_flags;
            self.descend_unknown = if (af & SC_DESCEND_UNKNOWN) != 0 {
                Flag::Raised
            } else {
                Flag::Lowered
            };
            self.has_token_roots = if (af & SC_HAS_TOKEN_ROOT) != 0 {
                Flag::Raised
            } else {
                Flag::Lowered
            };
            self.file_needs_ancestors = if (af & SC_NEEDS_ANCESTORS) != 0 {
                Flag::Raised
            } else {
                Flag::Lowered
            };
        } else {
            self.trie_live.resize(trie_words, BitWord(0));
            self.kind_flags.resize(kind_count, KindFlagBits(0));
            self.kind_tok_scratch.resize(kind_count, KindTokCount(0));
            self.file_descend = DESCEND_BITS_EMPTY;
            self.descend_unknown = Flag::Lowered;
            self.has_token_roots = Flag::Lowered;
            self.file_needs_ancestors = Flag::Lowered;
        }

        let word_len = self.admitted_bits.len();
        for word_idx in 0..word_len {
            let Some(&admit_word) = self.admitted_bits.get(word_idx) else {
                break;
            };
            let delta = if use_always_base {
                let always_mask = match base.always_emit_bits.get(word_idx) {
                    Some(&word) => word,
                    None => 0_u64,
                };
                admit_word.0 & !always_mask
            } else {
                admit_word.0
            };
            if delta != 0 {
                self.apply_activation_word(base, WordIndex(word_idx), RawBitMask(delta));
            }
        }
        let words = self.file_descend.0;
        let base_words = if use_always_base {
            base.always_file_descend.0
        } else {
            DESCEND_BITS_EMPTY.0
        };
        for (word_idx, (word, base_word)) in words.into_iter().zip(base_words).enumerate() {
            let added = word & !base_word;
            if added != 0 {
                self.mark_descend_word(WordIndex(word_idx), RawBitMask(added));
            }
        }
        if self.descend_unknown == Flag::Raised
            && (!use_always_base || (base.always_flags & SC_DESCEND_UNKNOWN) == 0)
            && let Some(tail) = self.kind_flags.get_mut(KNOWN_KIND_LIMIT..)
        {
            for kf in tail {
                kf.0 |= KF_DESCEND;
            }
        }
        let kind_tries = match phase {
            TablePhase::Emit | TablePhase::Invalid => &program.body.kind_tries,
            TablePhase::Exclude => &program.body.exclude_kind_tries,
        };
        self.rebuild_effective_kind_trie(&program.body.trie_arena, kind_tries);

        let admit_cap = TABLE_RETAIN_FLOOR.max(self.admitted_bits.len());
        self.cached_admitted_bits.clear();
        if self.cached_admitted_bits.capacity() > admit_cap.saturating_mul(2) {
            self.cached_admitted_bits.shrink_to(admit_cap);
        }
        self.cached_admitted_bits
            .extend_from_slice(&self.admitted_bits);
        self.cached_file_descend = self.file_descend;
        self.cached_descend_unknown = self.descend_unknown;
        self.cached_has_token_roots = self.has_token_roots;
        self.cached_needs_ancestors = self.file_needs_ancestors;
        self.cached_phase = phase;
        self.cached_program_id = ProgramCacheId(base.program_id);
    }

    /// Prepare lexical-only token screening and flat/direct token selection from resolved `token_masks`.
    pub(super) fn prepare_lexical_with_masks(
        &mut self,
        program: &DirectProgram,
        source: SourceBytes<'_>,
        token_masks: TokenKindMasks,
    ) -> LexicalRootPlan {
        self.apply_lexical_token_screens_with_masks(program, token_masks);
        self.active_token_roots.clear();
        self.active_token_roots.shrink_to(TABLE_RETAIN_FLOOR);
        self.last_semantic_summary = FileSemanticSummary::Unsupported;
        let empty_source_no_tokens = source.0.is_empty() && token_masks.present == KindMask::EMPTY;
        let mut flat_scope = TokenScopeMode::OnlyMasked;
        let mut flat_mask = KindMask::EMPTY;
        let mut has_flat_tokens = Flag::Lowered;
        let mut direct_scope = TokenScopeMode::OnlyMasked;
        let mut direct_mask = KindMask::EMPTY;
        if !empty_source_no_tokens {
            for &cid in &program.body.token_root_clauses {
                if self.bit_is_set(cid) == Flag::Lowered {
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
                if tr.flat_scope == Flag::Raised {
                    if tr.kinds.is_empty() {
                        flat_scope = TokenScopeMode::AllTokens;
                        has_flat_tokens = Flag::Raised;
                    } else if tables_screens::any_kind_in_mask(&tr.kinds, token_masks.present)
                        == Flag::Raised
                    {
                        flat_mask.extend(tr.kinds.iter().copied());
                        has_flat_tokens = Flag::Raised;
                    }
                } else if tr.kinds.is_empty() {
                    direct_scope = TokenScopeMode::AllTokens;
                    self.active_token_roots.push(cid);
                } else if tables_screens::any_kind_in_mask(&tr.kinds, token_masks.present)
                    == Flag::Raised
                {
                    direct_mask.extend(tr.kinds.iter().copied());
                    self.active_token_roots.push(cid);
                } else {
                    // Clause requires absent token kinds.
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

    /// Build the per-file `TokenRootPlan` strictly from kind masks without populating `active_token_roots`.
    fn build_token_root_plan(
        &mut self,
        program: &DirectProgram,
        token_masks: &TokenKindMasks,
    ) -> TokenRootPlan {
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
        let token_masks = self.apply_post_parse_kind_screens(program);
        self.apply_semantic_summary_screens(program);
        let any_active = if self.scratch.admitted_bits.iter().any(|word| word.0 != 0) {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        self.scratch.has_any_active_clauses = any_active;
        if any_active == Flag::Lowered {
            self.scratch.cached_program_id = ProgramCacheId([0, 0]);
            self.scratch.cached_phase = TablePhase::Invalid;
            self.scratch.trie_live.fill(BitWord(0));
            self.scratch.kind_flags.fill(KindFlagBits(0));
            self.scratch.effective_kind_trie.fill(TRIE_EMPTY);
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
        self.scratch.ensure_tables_built(program, TablePhase::Emit);
        self.build_token_root_plan(program, &token_masks)
    }

    /// Populate targeted Phase-2 tables strictly for admitted `exclude` clauses of rules that hit.
    pub(super) fn prepare_exclude_tables_session(
        &mut self,
        program: &DirectProgram,
    ) -> ExcludePlan {
        let tree_masks = if self.scratch.needs_tokens == Flag::Raised {
            self.collect_exclude_all_masks()
        } else {
            self.collect_exclude_node_masks()
        };
        let activation = self.mark_active_exclude_clauses(program, &tree_masks);
        if activation.any == Flag::Lowered {
            self.scratch.has_exclude_hit_spans = Flag::Lowered;
            self.scratch.has_exclude_rule_hits = Flag::Lowered;
            return ExcludePlan::Inactive;
        }
        self.scratch.has_exclude_rule_hits = if self.scratch.exclude_spans_exact == Flag::Raised
            && !self.scratch.exclude_rule_hits.is_empty()
        {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        self.scratch.has_exclude_hit_spans = if activation.all_exclude_in_root == Flag::Raised
            && self.scratch.has_exclude_rule_hits == Flag::Raised
        {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        self.scratch
            .ensure_tables_built(program, TablePhase::Exclude);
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
        let mut sem_summary = self.scratch.last_semantic_summary;
        let mut sem_queried = if matches!(sem_summary, FileSemanticSummary::Supported(_)) {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        self.scratch.admitted_bits.fill(BitWord(0));
        let mut all_exclude_in_root = Flag::Raised;
        let mut any = Flag::Lowered;
        for &cid in &base.exclude_deltas {
            if self.exclude_bit_is_set(cid) == Flag::Lowered {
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
            if let Some(word) = self.scratch.admitted_bits.get_mut(cid.0 >> WORD_SHIFT) {
                word.0 |= 1_u64 << (cid.0 & WORD_MASK);
            }
        }
        ExcludeActivation {
            any,
            all_exclude_in_root,
        }
    }
}
