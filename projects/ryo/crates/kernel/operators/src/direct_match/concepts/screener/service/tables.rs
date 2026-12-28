//! Per-file trie-liveness and kind-flag table preparation for `ScreenerService`.

mod effective_trie;
mod screens;

use self::effective_trie::rebuild_effective_kind_trie;
use self::screens::{
    TreeKindMasks, apply_lexical_token_screens, apply_node_tree_screens,
    apply_semantic_summary_screens, apply_token_tree_screens, clause_passes_tree_kinds,
};
use super::screen::or_descend_bits;
use super::token_plan::build_token_root_plan;
use super::{ScreenPoint, ScreenerReader, ScreenerService};
use crate::direct_match::concepts::evaluator::interface::EvaluatorServicePort;
use crate::direct_match::concepts::screener::constants::{KF_ACTIVE, KF_CACHE_TOKS, KF_DESCEND};
use crate::direct_match::concepts::screener::interface::ScreenerTableSessionServicePort;
use crate::direct_match::concepts::screener::types::{
    ExcludePlan, LexicalRootPlan, ScreenWorkerScratch, TokenRootPlan,
};
use crate::direct_match::concepts::vm_ir::schema::TRIE_EMPTY;
use crate::direct_match::schema::internal::{
    BaseAdmitState, SC_DESCEND_UNKNOWN, SC_HAS_TOKEN_ROOT, SC_NEEDS_ANCESTORS, ScreenedClauseDelta,
    TokenRootPresence,
};
use crate::direct_match::schema::{
    BitWord, DescendBits, DirectProgram, KindFlagBits, KindTokCount, SourceBytes,
};
use instrumentation::Instruments;
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_tree::interface::{
    LexicalFileServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    FileSemanticSummary, KindMask, MaskAvailability, TokenKindMasks, TokenSelection,
};

/// Minimum retained capacity floor for per-program scratch tables on a worker.
const TABLE_RETAIN_FLOOR: usize = 512;

/// Cohesive per-file table merger pairing worker scratch with the compiled `BaseAdmitState`.
struct TableMerger<'a> {
    /// Reusable per-worker screening buffers.
    scratch: &'a mut ScreenWorkerScratch,
    /// Compiled base-admit tables and deltas for the active program.
    base: &'a BaseAdmitState,
}

impl TableMerger<'_> {
    /// Set `KF_DESCEND` on `self.scratch.kind_flags` for every set bit in one 64-bit word.
    #[inline]
    fn mark_descend_word(&mut self, word_idx: usize, mut bits: u64) {
        let base_kind = word_idx << 6_u32;
        while bits != 0 {
            let Ok(bit) = usize::try_from(bits.trailing_zeros()) else {
                break;
            };
            bits &= bits - 1;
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
                    .is_some_and(|count| count.0 >= 2);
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
                self.mark_descend_word(word_idx, word);
            }
        }
        if self.scratch.descend_unknown == Flag::Raised
            && let Some(tail) = self.scratch.kind_flags.get_mut(1024..)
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
                self.mark_descend_word(word_idx, word);
            }
        }
        if self.scratch.descend_unknown == Flag::Raised
            && self.base.descend_unknown == Flag::Lowered
            && let Some(tail) = self.scratch.kind_flags.get_mut(1024..)
        {
            for kf in tail {
                kf.0 |= KF_DESCEND;
            }
        }
    }

    /// Apply all live screened emit deltas set in one 64-bit word.
    #[inline]
    fn apply_screened_delta_word(&mut self, word_idx: usize, mut live: u64) {
        let base_cid = word_idx << 6_u32;
        while live != 0 {
            let Ok(bit) = usize::try_from(live.trailing_zeros()) else {
                break;
            };
            live &= live - 1;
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
        if self.scratch.cached_tables_program != self.base.program_id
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
            let cur_live = self
                .scratch
                .admitted_bits
                .get(word_idx)
                .map_or(0_u64, |word| word.0 & delta_mask);
            if cur_live != cached_word {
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
            let live = self
                .scratch
                .admitted_bits
                .get(word_idx)
                .map_or(0_u64, |word| word.0 & delta_mask);
            self.scratch.cached_delta_words.push(live);
            if live != 0 {
                self.apply_screened_delta_word(word_idx, live);
            }
        }
        self.merge_extra_descend_flags(extra_descend);
        rebuild_effective_kind_trie(
            self.scratch,
            &program.body.trie_arena,
            &program.body.kind_tries,
        );
        self.scratch.cached_extra_descend = *extra_descend;
        self.scratch.cached_descend_unknown = self.scratch.descend_unknown;
        self.scratch.cached_tables_program = self.base.program_id;
    }
}

/// Compute descend bits raised in `file_descend` that are not already pre-merged in `base_descend`.
#[inline]
fn compute_extra_descend(file_descend: &DescendBits, base_descend: &DescendBits) -> DescendBits {
    let mut extra = DescendBits::empty();
    for ((dst, &file_word), &base_word) in
        extra.0.iter_mut().zip(&file_descend.0).zip(&base_descend.0)
    {
        *dst = file_word & !base_word;
    }
    extra
}

/// Snapshot node-only kind masks from `tree` for Phase-2 exclude filtering.
fn collect_exclude_node_masks<T>(tree: &T) -> TreeKindMasks
where
    T: SyntaxTreeServicePort,
{
    let (check_nodes, absent_nodes) = match tree.absent_node_mask() {
        ryo_language::walk::concepts::syntax_tree::schema::AbsentNodeMask::Supported(mask) => {
            (Flag::Raised, mask)
        }
        ryo_language::walk::concepts::syntax_tree::schema::AbsentNodeMask::Unsupported => {
            (Flag::Lowered, KindMask::EMPTY)
        }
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

/// Snapshot node and token kind masks from `tree` for Phase-2 exclude filtering.
fn collect_exclude_all_masks<T>(tree: &T) -> TreeKindMasks
where
    T: SyntaxTreeServicePort,
{
    let (check_nodes, absent_nodes) = match tree.absent_node_mask() {
        ryo_language::walk::concepts::syntax_tree::schema::AbsentNodeMask::Supported(mask) => {
            (Flag::Raised, mask)
        }
        ryo_language::walk::concepts::syntax_tree::schema::AbsentNodeMask::Unsupported => {
            (Flag::Lowered, KindMask::EMPTY)
        }
    };
    let token_masks = tree.token_kind_masks();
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

/// Recompute `file_descend`, `descend_unknown`, `has_token_roots`, and `file_needs_ancestors`
/// strictly from surviving admitted clauses after `semantic_summary()` deactivates one or more clauses.
fn recompute_surviving_file_flags(scratch: &mut ScreenWorkerScratch, base: &BaseAdmitState) {
    scratch.file_descend = base.descend_bits;
    scratch.descend_unknown = base.descend_unknown;
    scratch.has_token_roots = base.has_token_roots;
    scratch.file_needs_ancestors = base.needs_ancestors;
    let descend_words = base.descend_words;
    for meta in &base.emit_screened_meta {
        let cidx = usize::from(meta.cid);
        if scratch.admitted.get(cidx) != Some(&Flag::Raised) {
            continue;
        }
        if let Some(pool_bits) = base.descend_pool.get(usize::from(meta.descend_idx)) {
            or_descend_bits(&mut scratch.file_descend, pool_bits, descend_words);
        }
        if (meta.flags & SC_DESCEND_UNKNOWN) != 0 {
            scratch.descend_unknown = Flag::Raised;
        }
        if (meta.flags & SC_HAS_TOKEN_ROOT) != 0 {
            scratch.has_token_roots = Flag::Raised;
        }
        if (meta.flags & SC_NEEDS_ANCESTORS) != 0 {
            scratch.file_needs_ancestors = Flag::Raised;
        }
    }
}

/// Prepare lexical-only token screening and flat token selection for a rejected `LexicalFileServicePort`.
pub(super) fn prepare_lexical_only<L>(
    lexical: &L,
    scratch: &mut ScreenWorkerScratch,
    program: &DirectProgram,
) -> LexicalRootPlan
where
    L: LexicalFileServicePort,
{
    let token_masks = apply_lexical_token_screens(lexical, scratch, program);
    let has_token_mask = token_masks.availability == MaskAvailability::Supported;
    scratch.active_token_roots.clear();
    scratch.active_flat_token_roots.clear();
    scratch.active_tok_spans.clear();
    scratch.has_exact_tok_spans = Flag::Lowered;
    scratch.last_semantic_summary = FileSemanticSummary::Unsupported;
    let mut flat_all = Flag::Lowered;
    let mut flat_mask = KindMask::EMPTY;
    let mut direct_all = Flag::Lowered;
    let mut direct_mask = KindMask::EMPTY;
    for &cid in &program.body.token_root_clauses {
        if scratch.admitted.get(cid.0) != Some(&Flag::Raised) {
            continue;
        }
        let Some(clause) = program.body.clauses.get(cid.0) else {
            continue;
        };
        if program.body.is_rule_syntax_independent(clause.rule) == Flag::Lowered {
            continue;
        }
        let TokenRootPresence::Token(tr) = &clause.token_root else {
            continue;
        };
        let (target_all, target_mask, target_list) = if tr.flat_scope == Flag::Raised {
            (
                &mut flat_all,
                &mut flat_mask,
                &mut scratch.active_flat_token_roots,
            )
        } else {
            (
                &mut direct_all,
                &mut direct_mask,
                &mut scratch.active_token_roots,
            )
        };
        if tr.kinds.is_empty() {
            *target_all = Flag::Raised;
            target_list.push(cid);
        } else {
            let any_present = if has_token_mask {
                tr.kinds
                    .iter()
                    .any(|&kind| token_masks.present[kind] == Flag::Raised)
            } else {
                tr.kinds
                    .iter()
                    .any(|&kind| lexical.has_token_kind(kind) == Flag::Raised)
            };
            if any_present {
                target_mask.extend(tr.kinds.iter().copied());
                target_list.push(cid);
            }
        }
    }
    let has_flat_tokens = if scratch.active_flat_token_roots.is_empty() {
        Flag::Lowered
    } else {
        Flag::Raised
    };
    let flat_selection = if flat_all == Flag::Raised {
        TokenSelection::All
    } else {
        TokenSelection::Only(flat_mask)
    };
    let has_direct_tokens = if scratch.active_token_roots.is_empty() {
        Flag::Lowered
    } else {
        Flag::Raised
    };
    let direct_selection = if direct_all == Flag::Raised {
        TokenSelection::All
    } else {
        TokenSelection::Only(direct_mask)
    };
    scratch.has_any_active_clauses = if scratch.admitted_bits.iter().any(|word| word.0 != 0) {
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

impl<E: EvaluatorServicePort, I: Instruments, T: SyntaxTreeServicePort>
    ScreenerTableSessionServicePort for ScreenerReader<'_, ScreenerService<E, I>, T>
{
    fn prepare_tables(
        &mut self,
        program: &DirectProgram,
        source: SourceBytes<'_>,
    ) -> TokenRootPlan {
        let started = self.owner.instruments.enter(ScreenPoint::Prepare.into());
        let scratch = &mut self.scratch.0;
        apply_node_tree_screens(self.tree, scratch, program);
        let token_masks = apply_token_tree_screens(self.tree, scratch, program);
        let sem_pruned = apply_semantic_summary_screens(self.tree, scratch, program);
        if sem_pruned == Flag::Raised {
            recompute_surviving_file_flags(scratch, &program.body.base_admit);
        }
        scratch.has_any_active_clauses = if scratch.admitted_bits.iter().any(|word| word.0 != 0) {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        if scratch.has_any_active_clauses == Flag::Lowered {
            scratch.cached_tables_program = 0;
            scratch.trie_live.fill(BitWord(0));
            scratch.kind_flags.fill(KindFlagBits(0));
            scratch.effective_kind_trie.fill(TRIE_EMPTY);
            scratch.active_token_roots.clear();
            scratch.active_flat_token_roots.clear();
            scratch.active_tok_spans.clear();
            scratch.has_exact_tok_spans = Flag::Lowered;
            self.owner.instruments.leave(started, &[]);
            return TokenRootPlan {
                check_tokens: Flag::Lowered,
                selection: TokenSelection::Only(KindMask::EMPTY),
                owner_kind_mask: KindMask::EMPTY,
                all_owners_eligible: Flag::Lowered,
                has_flat_tokens: Flag::Lowered,
                flat_selection: TokenSelection::Only(KindMask::EMPTY),
            };
        }
        let token_plan = build_token_root_plan(self.tree, scratch, program, source, &token_masks);
        let base = &program.body.base_admit;
        let extra_descend = compute_extra_descend(&scratch.file_descend, &base.descend_bits);
        let mut merger = TableMerger { scratch, base };
        if merger.emit_tables_cache_hit(&extra_descend) == Flag::Lowered {
            merger.rebuild_emit_tables(&extra_descend, program);
        }
        self.owner.instruments.leave(started, &[]);
        token_plan
    }

    fn prepare_exclude_tables(
        &mut self,
        program: &DirectProgram,
        source: SourceBytes<'_>,
    ) -> ExcludePlan {
        let started = self
            .owner
            .instruments
            .enter(ScreenPoint::PrepareExclude.into());
        let base = &program.body.base_admit;
        let tree_masks = if self.scratch.0.needs_tokens == Flag::Raised {
            collect_exclude_all_masks(self.tree)
        } else {
            collect_exclude_node_masks(self.tree)
        };
        let scratch = &mut self.scratch.0;
        let (any, all_exclude_in_root) =
            mark_active_exclude_clauses(self.tree, scratch, program, &tree_masks);
        if any == Flag::Lowered {
            scratch.has_exclude_hit_spans = Flag::Lowered;
            scratch.has_exclude_rule_hits = Flag::Lowered;
            self.owner.instruments.leave(started, &[]);
            return ExcludePlan::Inactive;
        }
        scratch.has_exclude_rule_hits = if scratch.exclude_spans_exact == Flag::Raised
            && !scratch.exclude_rule_hits.is_empty()
        {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        scratch.has_exclude_hit_spans = if all_exclude_in_root == Flag::Raised
            && scratch.has_exclude_rule_hits == Flag::Raised
        {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        scratch.cached_tables_program = 0;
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
        rebuild_effective_kind_trie(
            scratch,
            &program.body.trie_arena,
            &program.body.exclude_kind_tries,
        );
        let exclude_token_masks = if tree_masks.has_token_mask == Flag::Raised {
            TokenKindMasks::supported(tree_masks.present_tokens, tree_masks.adjacent_tokens)
        } else {
            TokenKindMasks::UNSUPPORTED
        };
        let token_plan =
            build_token_root_plan(self.tree, scratch, program, source, &exclude_token_masks);
        self.owner.instruments.leave(started, &[]);
        ExcludePlan::Active(Box::new(token_plan))
    }
}

/// Filter Phase-2 exclude clauses by hit rules, semantic summary, and tree kind presence.
fn mark_active_exclude_clauses<T>(
    tree: &T,
    scratch: &mut ScreenWorkerScratch,
    program: &DirectProgram,
    tree_masks: &TreeKindMasks,
) -> (Flag, Flag)
where
    T: SyntaxTreeServicePort,
{
    let base = &program.body.base_admit;
    let descend_words = base.descend_words;
    let mut sem_summary = scratch.last_semantic_summary;
    let mut sem_queried = if matches!(sem_summary, FileSemanticSummary::Supported(_)) {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    scratch.admitted_bits.fill(BitWord(0));
    scratch.file_descend = DescendBits::empty();
    scratch.descend_unknown = Flag::Lowered;
    scratch.has_token_roots = Flag::Lowered;
    scratch.file_needs_ancestors = Flag::Lowered;
    let mut all_exclude_in_root = Flag::Raised;
    let mut any = Flag::Lowered;
    for delta in &base.exclude_deltas {
        let cid = delta.clause;
        if scratch.admitted.get(cid.0) != Some(&Flag::Raised) {
            continue;
        }
        let Some(clause) = program.body.clauses.get(cid.0) else {
            continue;
        };
        if scratch.hit_rules.get(clause.rule.0).copied() != Some(Flag::Raised) {
            continue;
        }
        if clause.required_semantic.is_empty() == Flag::Lowered {
            if sem_queried == Flag::Lowered {
                sem_summary = tree.semantic_summary();
                sem_queried = Flag::Raised;
            }
            if let FileSemanticSummary::Supported(summary) = sem_summary
                && summary.contains(clause.required_semantic) == Flag::Lowered
            {
                continue;
            }
        }
        if (tree_masks.check_nodes == Flag::Raised || tree_masks.check_tokens == Flag::Raised)
            && clause_passes_tree_kinds(tree, clause, tree_masks) == Flag::Lowered
        {
            continue;
        }
        any = Flag::Raised;
        if clause.exclude_in_root == Flag::Lowered {
            all_exclude_in_root = Flag::Lowered;
        }
        if let Some(word) = scratch.admitted_bits.get_mut(cid.0 >> 6_u32) {
            word.0 |= 1_u64 << (cid.0 & 63);
        }
        or_descend_bits(
            &mut scratch.file_descend,
            &clause.descend_bits,
            descend_words,
        );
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
    (any, all_exclude_in_root)
}
