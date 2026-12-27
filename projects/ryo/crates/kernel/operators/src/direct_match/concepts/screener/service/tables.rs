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
    BaseAdmitState, ScreenedClauseDelta, TokenRootPresence, TrieWordMask,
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

/// OR a slice of word-packed trie masks into `trie_live`.
#[inline]
fn mark_delta_trie_words(trie_live: &mut [BitWord], words: &[TrieWordMask]) {
    for &entry in words {
        if let Ok(word_idx) = usize::try_from(entry.word)
            && let Some(word) = trie_live.get_mut(word_idx)
        {
            word.0 |= entry.mask;
        }
    }
}

/// Apply kind-activity and token-cache flags for one live `delta`'s root kinds.
#[inline]
fn mark_delta_kinds(
    kind_flags: &mut [KindFlagBits],
    kind_tok_scratch: &mut [KindTokCount],
    kinds: &[u16],
    delta: &ScreenedClauseDelta,
) {
    for &k16 in kinds {
        let kidx = usize::from(k16);
        if let Some(flag) = kind_flags.get_mut(kidx) {
            flag.0 |= KF_ACTIVE;
        }
        if delta.root_needs_tokens == Flag::Raised
            && let Some(count) = kind_tok_scratch.get_mut(kidx)
        {
            count.0 = count.0.saturating_add(1);
        }
        let count_ge_two = kind_tok_scratch.get(kidx).is_some_and(|count| count.0 >= 2);
        if (delta.reuses_root_tokens == Flag::Raised || count_ge_two)
            && let Some(flag) = kind_flags.get_mut(kidx)
        {
            flag.0 |= KF_CACHE_TOKS;
        }
    }
}

/// Set `KF_DESCEND` on `kind_flags` for every set bit in one 64-bit `file_descend` word.
#[inline]
fn mark_descend_word(kind_flags: &mut [KindFlagBits], word_idx: usize, mut bits: u64) {
    let base = word_idx << 6_u32;
    while bits != 0 {
        let Ok(bit) = usize::try_from(bits.trailing_zeros()) else {
            break;
        };
        bits &= bits - 1;
        if let Some(kf) = kind_flags.get_mut(base | bit) {
            kf.0 |= KF_DESCEND;
        }
    }
}

/// Apply one admitted `ScreenedClauseDelta` into `trie_live` and `kind_flags`.
#[inline]
fn apply_one_delta(
    scratch: &mut ScreenWorkerScratch,
    base: &BaseAdmitState,
    delta: &ScreenedClauseDelta,
) {
    if let Ok(tstart) = usize::try_from(delta.trie_start)
        && let Ok(tlen) = usize::try_from(delta.trie_len)
        && let Some(words) = base.delta_trie_words.get(tstart..tstart + tlen)
    {
        mark_delta_trie_words(&mut scratch.trie_live, words);
    }
    if let Ok(kstart) = usize::try_from(delta.kind_start)
        && let Some(kinds) = base
            .delta_kinds
            .get(kstart..kstart + usize::from(delta.kind_len))
    {
        mark_delta_kinds(
            &mut scratch.kind_flags,
            &mut scratch.kind_tok_scratch,
            kinds,
            delta,
        );
    }
}

/// Merge `file_descend` bits into `scratch.kind_flags`.
#[inline]
fn merge_descend_flags(scratch: &mut ScreenWorkerScratch) {
    for (word_idx, &word) in scratch.file_descend.0.iter().enumerate() {
        if word != 0 {
            mark_descend_word(&mut scratch.kind_flags, word_idx, word);
        }
    }
    if scratch.descend_unknown == Flag::Raised
        && let Some(tail) = scratch.kind_flags.get_mut(1024..)
    {
        for kf in tail {
            kf.0 |= KF_DESCEND;
        }
    }
}

/// Apply all live screened emit deltas set in one 64-bit word.
#[inline]
fn apply_screened_delta_word(
    scratch: &mut ScreenWorkerScratch,
    base: &BaseAdmitState,
    word_idx: usize,
    mut live: u64,
) {
    let base_cid = word_idx << 6_u32;
    while live != 0 {
        let Ok(bit) = usize::try_from(live.trailing_zeros()) else {
            break;
        };
        live &= live - 1;
        let cid_idx = base_cid | bit;
        if let Some(&slot) = base.screened_delta_slot.get(cid_idx)
            && let Some(delta) = base.screened_deltas.get(usize::from(slot))
        {
            apply_one_delta(scratch, base, delta);
        }
    }
}

/// Apply live Phase-1 screened emit deltas via bitset intersection, then merge `KF_DESCEND` bits.
fn apply_screened_deltas_and_descend(scratch: &mut ScreenWorkerScratch, base: &BaseAdmitState) {
    for (word_idx, &delta_mask) in base.screened_delta_bits.iter().enumerate() {
        let Some(admit_word) = scratch.admitted_bits.get(word_idx) else {
            break;
        };
        let live = admit_word.0 & delta_mask;
        if live != 0 {
            apply_screened_delta_word(scratch, base, word_idx, live);
        }
    }
    merge_descend_flags(scratch);
}

/// Apply live Phase-2 exclude deltas into `trie_live` and `kind_flags`, then merge `KF_DESCEND` bits.
fn apply_deltas_and_descend(
    scratch: &mut ScreenWorkerScratch,
    base: &BaseAdmitState,
    deltas: &[ScreenedClauseDelta],
) {
    for delta in deltas {
        if scratch.bit_is_set(delta.clause) == Flag::Lowered {
            continue;
        }
        apply_one_delta(scratch, base, delta);
    }
    merge_descend_flags(scratch);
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
        let trie_cap = TABLE_RETAIN_FLOOR.max(base.trie_live.len());
        self.owner.scratch.trie_live.clear();
        if self.owner.scratch.trie_live.capacity() > trie_cap {
            self.owner.scratch.trie_live.shrink_to(trie_cap);
        }
        self.owner
            .scratch
            .trie_live
            .extend_from_slice(&base.trie_live);
        let kind_cap = TABLE_RETAIN_FLOOR.max(base.kind_flags.len());
        self.owner.scratch.kind_flags.clear();
        if self.owner.scratch.kind_flags.capacity() > kind_cap {
            self.owner.scratch.kind_flags.shrink_to(kind_cap);
        }
        self.owner
            .scratch
            .kind_flags
            .extend_from_slice(&base.kind_flags);
        let tok_cap = TABLE_RETAIN_FLOOR.max(base.kind_tok_counts.len());
        self.owner.scratch.kind_tok_scratch.clear();
        if self.owner.scratch.kind_tok_scratch.capacity() > tok_cap {
            self.owner.scratch.kind_tok_scratch.shrink_to(tok_cap);
        }
        self.owner
            .scratch
            .kind_tok_scratch
            .extend_from_slice(&base.kind_tok_counts);
        apply_screened_deltas_and_descend(&mut self.owner.scratch, base);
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
        scratch.trie_live.fill(BitWord(0));
        scratch.kind_flags.fill(KindFlagBits(0));
        scratch.kind_tok_scratch.fill(KindTokCount(0));
        apply_deltas_and_descend(scratch, base, &base.exclude_deltas);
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
