//! Per-file trie-liveness and kind-flag table preparation for `ScreenerService`.

mod screens;

use self::screens::{
    TreeKindMasks, apply_node_tree_screens, apply_token_tree_screens, clause_passes_tree_kinds,
};
use super::screen::or_descend_bits;
use super::token_plan::build_token_root_plan;
use super::{ScreenPoint, ScreenerReader, ScreenerService};
use crate::direct_match::concepts::evaluator::interface::EvaluatorServicePort;
use crate::direct_match::concepts::screener::constants::{KF_ACTIVE, KF_CACHE_TOKS, KF_DESCEND};
use crate::direct_match::concepts::screener::interface::ScreenerTableSessionServicePort;
use crate::direct_match::concepts::screener::types::{
    ExcludePlan, ScreenWorkerScratch, TokenRootPlan,
};
use crate::direct_match::schema::internal::{
    BaseAdmitState, ScreenedClauseDelta, TokenRootPresence,
};
use crate::direct_match::schema::{
    BitWord, DescendBits, DirectProgram, KindFlagBits, KindTokCount, SourceBytes,
};
use instrumentation::Instruments;
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{
    KindMask, MaskAvailability, TokenKindMasks,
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

    /// Check whether `trie_live` and `kind_flags` from the previous file are an exact cache hit.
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

    /// Rebuild `trie_live` and `kind_flags` from `self.base` + active screened deltas and update cache key.
    fn rebuild_emit_tables(&mut self, extra_descend: &DescendBits) {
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

impl<E: EvaluatorServicePort, I: Instruments, T: SyntaxTreeServicePort>
    ScreenerTableSessionServicePort for ScreenerReader<'_, ScreenerService<E, I>, T>
{
    fn prepare_tables(
        &mut self,
        program: &DirectProgram,
        source: SourceBytes<'_>,
    ) -> TokenRootPlan {
        let started = self.owner.instruments.enter(ScreenPoint::Prepare.into());
        apply_node_tree_screens(self.tree, &mut self.owner.scratch, program);
        let token_masks = apply_token_tree_screens(self.tree, &mut self.owner.scratch, program);
        let token_plan = build_token_root_plan(
            self.tree,
            &mut self.owner.scratch,
            program,
            source,
            &token_masks,
        );
        let base = &program.body.base_admit;
        let extra_descend =
            compute_extra_descend(&self.owner.scratch.file_descend, &base.descend_bits);
        let mut merger = TableMerger {
            scratch: &mut self.owner.scratch,
            base,
        };
        if merger.emit_tables_cache_hit(&extra_descend) == Flag::Lowered {
            merger.rebuild_emit_tables(&extra_descend);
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
        let descend_words = base.descend_words;
        let tree_masks = if self.owner.scratch.needs_tokens == Flag::Raised {
            collect_exclude_all_masks(self.tree)
        } else {
            collect_exclude_node_masks(self.tree)
        };
        let scratch = &mut self.owner.scratch;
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
            if (tree_masks.check_nodes == Flag::Raised || tree_masks.check_tokens == Flag::Raised)
                && clause_passes_tree_kinds(self.tree, clause, &tree_masks) == Flag::Lowered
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
