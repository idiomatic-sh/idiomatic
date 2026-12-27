//! Per-file trie-liveness and kind-flag table preparation for `ScreenerService`.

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
    BitWord, ClauseId, CompiledClause, DescendBits, DirectProgram, KindFlagBits, KindTokCount,
    RequiredAdjacentToken, SourceBytes,
};
use instrumentation::Instruments;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{
    KindMask, MaskAvailability, TokenKindMasks,
};
use ryo_language::{Flag, KindBits};

/// Minimum retained capacity floor for per-program scratch tables on a worker.
const TABLE_RETAIN_FLOOR: usize = 512;

/// Test whether every kind in `group` is absent from `absent_nodes`.
#[inline]
fn group_all_absent(group: &[KindBits], absent_nodes: KindMask) -> Flag {
    if group.iter().all(|&kind| absent_nodes[kind] == Flag::Raised) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Test whether any kind in `group` is present in `present_tokens`.
#[inline]
fn group_any_present(group: &[KindBits], present_tokens: KindMask) -> Flag {
    if group
        .iter()
        .any(|&kind| present_tokens[kind] == Flag::Raised)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Test whether any kind in `group` exists in `tree` via direct token lookup.
#[inline]
fn group_any_tree_token<T>(tree: &T, group: &[KindBits]) -> Flag
where
    T: SyntaxTreeServicePort,
{
    if group
        .iter()
        .any(|&kind| tree.has_token_kind(kind) == Flag::Raised)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Test whether every token kind bit set in `word` (at `word_idx`) is present in `tree`.
#[inline]
fn word_tokens_present<T>(tree: &T, word_idx: usize, mut bits: u64) -> Flag
where
    T: SyntaxTreeServicePort,
{
    while bits != 0 {
        let Ok(bit) = usize::try_from(bits.trailing_zeros()) else {
            break;
        };
        bits &= bits - 1;
        let kind = KindBits(u16::try_from((word_idx << 6_u32) | bit).unwrap_or(0));
        if tree.has_token_kind(kind) == Flag::Lowered {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Check upper-word (`>= 4`) node-mask intersections and disjunction groups for `clause`.
#[inline]
fn extra_node_screen_failed(clause: &CompiledClause, absent_nodes: KindMask) -> Flag {
    let clause_words = clause.req_node_mask.as_ref();
    let absent_words = absent_nodes.as_ref();
    if clause_words
        .get(4..)
        .zip(absent_words.get(4..))
        .is_some_and(|(lhs, rhs)| {
            lhs.iter()
                .zip(rhs)
                .any(|(&left, &right)| (left & right) != 0)
        })
    {
        return Flag::Raised;
    }
    for group in &clause.required_node_kinds {
        if group_all_absent(group, absent_nodes) == Flag::Raised {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Check upper-word (`>= 4`) token-mask gaps and disjunction groups for `clause`.
#[inline]
fn extra_token_screen_failed(clause: &CompiledClause, present_tokens: KindMask) -> Flag {
    let clause_words = clause.req_token_mask.as_ref();
    let present_words = present_tokens.as_ref();
    if clause_words
        .get(4..)
        .zip(present_words.get(4..))
        .is_some_and(|(lhs, rhs)| {
            lhs.iter()
                .zip(rhs)
                .any(|(&left, &right)| (left & !right) != 0)
        })
    {
        return Flag::Raised;
    }
    for group in &clause.required_token_kinds {
        if group_any_present(group, present_tokens) == Flag::Lowered {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Mark a slice of trie node IDs as live in `trie_live`.
#[inline]
fn mark_delta_trie_nodes(trie_live: &mut [BitWord], nodes: &[u32]) {
    for &nid in nodes {
        if let Ok(idx) = usize::try_from(nid)
            && let Some(word) = trie_live.get_mut(idx >> 6_u32)
        {
            word.0 |= 1_u64 << (idx & 63);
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

/// Test whether two `KindMask` bitsets share any set bit.
#[inline]
fn masks_intersect(lhs: KindMask, rhs: KindMask) -> Flag {
    if lhs
        .as_ref()
        .iter()
        .zip(rhs.as_ref())
        .take(16)
        .any(|(&left, &right)| (left & right) != 0)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Test whether every bit set in `req` is also set in `present`.
#[inline]
fn mask_subset(req: KindMask, present: KindMask) -> Flag {
    if req
        .as_ref()
        .iter()
        .zip(present.as_ref())
        .take(16)
        .any(|(&required, &avail)| (required & !avail) != 0)
    {
        Flag::Lowered
    } else {
        Flag::Raised
    }
}

/// Snapshot of syntax-tree node and token kind presence masks for clause filtering.
struct TreeKindMasks {
    /// Raised when the syntax tree supports absent-node kind masks.
    check_nodes: Flag,
    /// Mask of syntax node kinds absent from the parsed tree.
    absent_nodes: KindMask,
    /// Raised when token kind filtering is enabled for this file.
    check_tokens: Flag,
    /// Raised when the syntax tree provides bulk token kind masks.
    has_token_mask: Flag,
    /// Mask of token kinds present in the parsed tree.
    present_tokens: KindMask,
    /// Mask of token kinds with adjacent duplicates in the parsed tree.
    adjacent_tokens: KindMask,
}

/// Test whether `clause`'s required node and token kinds are satisfied by `tree` and `masks`.
#[inline]
fn clause_passes_tree_kinds<T>(tree: &T, clause: &CompiledClause, masks: &TreeKindMasks) -> Flag
where
    T: SyntaxTreeServicePort,
{
    if masks.check_nodes == Flag::Raised {
        if clause.req_node_mask_any == Flag::Raised
            && masks_intersect(clause.req_node_mask, masks.absent_nodes) == Flag::Raised
        {
            return Flag::Lowered;
        }
        for group in &clause.required_node_kinds {
            if group_all_absent(group, masks.absent_nodes) == Flag::Raised {
                return Flag::Lowered;
            }
        }
    }
    if masks.check_tokens == Flag::Raised {
        if masks.has_token_mask == Flag::Raised {
            if clause.req_token_mask_any == Flag::Raised
                && mask_subset(clause.req_token_mask, masks.present_tokens) == Flag::Lowered
            {
                return Flag::Lowered;
            }
            for group in &clause.required_token_kinds {
                if group_any_present(group, masks.present_tokens) == Flag::Lowered {
                    return Flag::Lowered;
                }
            }
            if let RequiredAdjacentToken::Kind(adj_kind) = clause.required_adj_token_kind
                && masks.adjacent_tokens[adj_kind] == Flag::Lowered
            {
                return Flag::Lowered;
            }
        } else {
            if clause.req_token_mask_any == Flag::Raised {
                for (word_idx, &word) in clause.req_token_mask.as_ref().iter().enumerate() {
                    if word != 0 && word_tokens_present(tree, word_idx, word) == Flag::Lowered {
                        return Flag::Lowered;
                    }
                }
            }
            for group in &clause.required_token_kinds {
                if group_any_tree_token(tree, group) == Flag::Lowered {
                    return Flag::Lowered;
                }
            }
            if let RequiredAdjacentToken::Kind(adj_kind) = clause.required_adj_token_kind
                && tree.has_token_kind(adj_kind) == Flag::Lowered
            {
                return Flag::Lowered;
            }
        }
    }
    Flag::Raised
}

/// Clear a clause's admission bit and flag in `scratch`.
#[inline]
fn reject_clause(scratch: &mut ScreenWorkerScratch, cid: ClauseId) {
    if let Some(word) = scratch.admitted_bits.get_mut(cid.0 >> 6_u32) {
        word.0 &= !(1_u64 << (cid.0 & 63));
    }
    if let Some(slot) = scratch.admitted.get_mut(cid.0) {
        *slot = Flag::Lowered;
    }
}

/// Filter admitted clauses against the syntax tree's absent-node kind mask.
fn apply_node_tree_screens<T>(tree: &T, scratch: &mut ScreenWorkerScratch, program: &DirectProgram)
where
    T: SyntaxTreeServicePort,
{
    let base = &program.body.base_admit;
    if base.node_tree_screens.is_empty() {
        return;
    }
    let ryo_language::walk::concepts::syntax_tree::schema::AbsentNodeMask::Supported(absent_nodes) =
        tree.absent_node_mask()
    else {
        return;
    };
    let absent_words = absent_nodes.as_ref();
    let (a0, a1, a2, a3) = (
        absent_words.first().copied().unwrap_or(0),
        absent_words.get(1).copied().unwrap_or(0),
        absent_words.get(2).copied().unwrap_or(0),
        absent_words.get(3).copied().unwrap_or(0),
    );
    for entry in &base.node_tree_screens {
        let cid = ClauseId(usize::from(entry.cid));
        if scratch.bit_is_set(cid) == Flag::Lowered {
            continue;
        }
        let [m0, m1, m2, m3] = entry.mask;
        let failed = ((m0 & a0) | (m1 & a1) | (m2 & a2) | (m3 & a3)) != 0
            || (entry.has_extra == Flag::Raised
                && program.body.clauses.get(cid.0).is_some_and(|clause| {
                    extra_node_screen_failed(clause, absent_nodes) == Flag::Raised
                }));
        if failed {
            reject_clause(scratch, cid);
        }
    }
}

/// Filter admitted clauses against the syntax tree's present and adjacent token kind masks,
/// returning the queried `TokenKindMasks` snapshot for reuse by `build_token_root_plan`.
fn apply_token_tree_screens<T>(
    tree: &T,
    scratch: &mut ScreenWorkerScratch,
    program: &DirectProgram,
) -> TokenKindMasks
where
    T: SyntaxTreeServicePort,
{
    let base = &program.body.base_admit;
    if scratch.needs_tokens == Flag::Lowered {
        return TokenKindMasks::UNSUPPORTED;
    }
    let token_masks = tree.token_kind_masks();
    if base.token_tree_screens.is_empty() {
        return token_masks;
    }
    if token_masks.availability == MaskAvailability::Supported {
        let present_tokens = token_masks.present;
        let adjacent_tokens = token_masks.adjacent;
        let present_words = present_tokens.as_ref();
        let (p0, p1, p2, p3) = (
            !present_words.first().copied().unwrap_or(0),
            !present_words.get(1).copied().unwrap_or(0),
            !present_words.get(2).copied().unwrap_or(0),
            !present_words.get(3).copied().unwrap_or(0),
        );
        for entry in &base.token_tree_screens {
            let cid = ClauseId(usize::from(entry.cid));
            if scratch.bit_is_set(cid) == Flag::Lowered {
                continue;
            }
            let [m0, m1, m2, m3] = entry.mask;
            let failed = ((m0 & p0) | (m1 & p1) | (m2 & p2) | (m3 & p3)) != 0
                || matches!(
                    entry.adj_tok,
                    RequiredAdjacentToken::Kind(adj_kind)
                        if adjacent_tokens[adj_kind] == Flag::Lowered
                )
                || (entry.has_extra == Flag::Raised
                    && program.body.clauses.get(cid.0).is_some_and(|clause| {
                        extra_token_screen_failed(clause, present_tokens) == Flag::Raised
                    }));
            if failed {
                reject_clause(scratch, cid);
            }
        }
    } else {
        let tree_masks = TreeKindMasks {
            check_nodes: Flag::Lowered,
            absent_nodes: KindMask::EMPTY,
            check_tokens: Flag::Raised,
            has_token_mask: Flag::Lowered,
            present_tokens: KindMask::EMPTY,
            adjacent_tokens: KindMask::EMPTY,
        };
        for entry in &base.token_tree_screens {
            let cid = ClauseId(usize::from(entry.cid));
            if scratch.bit_is_set(cid) == Flag::Lowered {
                continue;
            }
            if program.body.clauses.get(cid.0).is_some_and(|clause| {
                clause_passes_tree_kinds(tree, clause, &tree_masks) == Flag::Lowered
            }) {
                reject_clause(scratch, cid);
            }
        }
    }
    token_masks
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

/// Apply live clause deltas into `trie_live` and `kind_flags`, then merge `KF_DESCEND` bits.
fn apply_deltas_and_descend(
    scratch: &mut ScreenWorkerScratch,
    base: &BaseAdmitState,
    deltas: &[ScreenedClauseDelta],
) {
    for delta in deltas {
        if scratch.bit_is_set(delta.clause) == Flag::Lowered {
            continue;
        }
        if let Ok(tstart) = usize::try_from(delta.trie_start)
            && let Ok(tlen) = usize::try_from(delta.trie_len)
            && let Some(nodes) = base.delta_trie_nodes.get(tstart..tstart + tlen)
        {
            mark_delta_trie_nodes(&mut scratch.trie_live, nodes);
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
            .extend(base.kind_flags.iter().copied().map(KindFlagBits));
        let tok_cap = TABLE_RETAIN_FLOOR.max(base.kind_tok_counts.len());
        self.owner.scratch.kind_tok_scratch.clear();
        if self.owner.scratch.kind_tok_scratch.capacity() > tok_cap {
            self.owner.scratch.kind_tok_scratch.shrink_to(tok_cap);
        }
        self.owner
            .scratch
            .kind_tok_scratch
            .extend(base.kind_tok_counts.iter().copied().map(KindTokCount));
        apply_deltas_and_descend(&mut self.owner.scratch, base, &base.screened_deltas);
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
