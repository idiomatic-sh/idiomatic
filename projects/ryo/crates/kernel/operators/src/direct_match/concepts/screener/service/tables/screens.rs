//! Post-parse node-kind and token-kind tree screen filters for `ScreenerService`.

use crate::direct_match::concepts::screener::types::ScreenWorkerScratch;
use crate::direct_match::schema::{CompiledClause, DirectProgram, RequiredAdjacentToken};
use ryo_language::walk::concepts::syntax_tree::interface::{
    LexicalFileServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, FileSemanticSummary, KindMask, MaskAvailability, TokenKindMasks,
};
use ryo_language::{Flag, KindBits};

/// Zero-overhead iterator over set bit positions (`0..64`) of a single `u64` word.
struct SetBits(u64);

impl Iterator for SetBits {
    type Item = usize;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if self.0 == 0 {
            return None;
        }
        let bit = usize::try_from(self.0.trailing_zeros()).ok()?;
        self.0 &= self.0 - 1;
        Some(bit)
    }
}

/// Test whether every kind in `group` is absent from `absent_nodes`.
#[inline]
fn group_all_absent(group: &[KindBits], absent_nodes: KindMask) -> Flag {
    for &kind in group {
        if absent_nodes[kind] == Flag::Lowered {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Test whether any kind in `group` is present in `present_tokens`.
#[inline]
fn group_any_present(group: &[KindBits], present_tokens: KindMask) -> Flag {
    for &kind in group {
        if present_tokens[kind] == Flag::Raised {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Test whether any kind in `group` exists in `tree` via direct token lookup.
#[inline]
fn group_any_tree_token<T>(tree: &T, group: &[KindBits]) -> Flag
where
    T: SyntaxTreeServicePort,
{
    for &kind in group {
        if tree.has_token_kind(kind) == Flag::Raised {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Test whether every token kind bit set in `bits` (at `word_idx`) is present in `tree`.
#[inline]
fn word_tokens_present<T>(tree: &T, word_idx: usize, bits: u64) -> Flag
where
    T: SyntaxTreeServicePort,
{
    for bit in SetBits(bits) {
        let kind = KindBits(u16::try_from((word_idx << 6_u32) | bit).unwrap_or(0));
        if tree.has_token_kind(kind) == Flag::Lowered {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Test whether two `KindMask` bitsets share any set bit.
#[inline]
fn masks_intersect(lhs: KindMask, rhs: KindMask) -> Flag {
    for (&left, &right) in lhs.as_ref().iter().zip(rhs.as_ref()) {
        if (left & right) != 0 {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Test whether every bit set in `req` is also set in `present`.
#[inline]
fn mask_subset(req: KindMask, present: KindMask) -> Flag {
    for (&required, &avail) in req.as_ref().iter().zip(present.as_ref()) {
        if (required & !avail) != 0 {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Snapshot of syntax-tree node and token kind presence masks for clause filtering.
pub(super) struct TreeKindMasks {
    /// Raised when the syntax tree supports absent-node kind masks.
    pub(super) check_nodes: Flag,
    /// Mask of syntax node kinds absent from the parsed tree.
    pub(super) absent_nodes: KindMask,
    /// Raised when token kind filtering is enabled for this file.
    pub(super) check_tokens: Flag,
    /// Raised when the syntax tree provides bulk token kind masks.
    pub(super) has_token_mask: Flag,
    /// Mask of token kinds present in the parsed tree.
    pub(super) present_tokens: KindMask,
    /// Mask of token kinds with adjacent duplicates in the parsed tree.
    pub(super) adjacent_tokens: KindMask,
}

impl TreeKindMasks {
    /// Check upper-word (`>= 4`) node-mask intersections and disjunction groups for `clause`.
    #[inline]
    pub(super) fn extra_node_failed(clause: &CompiledClause, absent_nodes: KindMask) -> Flag {
        let clause_words = clause.req_node_mask.as_ref();
        let absent_words = absent_nodes.as_ref();
        if let Some((lhs, rhs)) = clause_words.get(4..).zip(absent_words.get(4..)) {
            for (&left, &right) in lhs.iter().zip(rhs) {
                if (left & right) != 0 {
                    return Flag::Raised;
                }
            }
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
    pub(super) fn extra_token_failed(clause: &CompiledClause, present_tokens: KindMask) -> Flag {
        let clause_words = clause.req_token_mask.as_ref();
        let present_words = present_tokens.as_ref();
        if let Some((lhs, rhs)) = clause_words.get(4..).zip(present_words.get(4..)) {
            for (&left, &right) in lhs.iter().zip(rhs) {
                if (left & !right) != 0 {
                    return Flag::Raised;
                }
            }
        }
        for group in &clause.required_token_kinds {
            if group_any_present(group, present_tokens) == Flag::Lowered {
                return Flag::Raised;
            }
        }
        Flag::Lowered
    }
}

/// Snapshot of bulk token presence/adjacency masks for 64-bit word screening.
struct BulkTokenScreenCtx {
    /// Inverted first 4 words of `present_tokens` for fast missing-kind intersection.
    missing_quad: [u64; 4],
    /// Mask of token kinds present in the parsed tree.
    present_tokens: KindMask,
    /// Mask of token kinds with adjacent duplicates in the parsed tree.
    adjacent_tokens: KindMask,
}

/// Cohesive tree-screen word evaluator pairing worker scratch with the compiled program.
struct TreeScreenRunner<'a> {
    /// Reusable per-worker screening buffers.
    scratch: &'a mut ScreenWorkerScratch,
    /// Compiled pack program being screened.
    program: &'a DirectProgram,
}

impl TreeScreenRunner<'_> {
    /// Evaluate all set bits in one 64-bit node-screen word, clearing rejected clauses in `self.scratch`.
    #[inline]
    fn screen_node_word(
        &mut self,
        absent_nodes: KindMask,
        absent_quad: [u64; 4],
        word_idx: usize,
        live: u64,
    ) {
        let base = &self.program.body.base_admit;
        let [a0, a1, a2, a3] = absent_quad;
        let mut rejected = 0_u64;
        let base_cid = word_idx << 6_u32;
        for bit in SetBits(live) {
            let cid_idx = base_cid | bit;
            let Some(&slot) = base.node_screen_slot.get(cid_idx) else {
                continue;
            };
            let Some(entry) = base.node_tree_screens.get(usize::from(slot)) else {
                continue;
            };
            let [m0, m1, m2, m3] = entry.mask;
            let failed = ((m0 & a0) | (m1 & a1) | (m2 & a2) | (m3 & a3)) != 0
                || (entry.has_extra == Flag::Raised
                    && self
                        .program
                        .body
                        .clauses
                        .get(cid_idx)
                        .is_some_and(|clause| {
                            TreeKindMasks::extra_node_failed(clause, absent_nodes) == Flag::Raised
                        }));
            if failed {
                rejected |= 1_u64 << bit;
                if let Some(flag) = self.scratch.admitted.get_mut(cid_idx) {
                    *flag = Flag::Lowered;
                }
            }
        }
        if rejected != 0
            && let Some(word_mut) = self.scratch.admitted_bits.get_mut(word_idx)
        {
            word_mut.0 &= !rejected;
        }
    }

    /// Evaluate all set bits in one 64-bit bulk token-screen word, clearing rejected clauses in `self.scratch`.
    #[inline]
    fn screen_token_bulk_word(&mut self, ctx: &BulkTokenScreenCtx, word_idx: usize, live: u64) {
        let base = &self.program.body.base_admit;
        let [p0, p1, p2, p3] = ctx.missing_quad;
        let mut rejected = 0_u64;
        let base_cid = word_idx << 6_u32;
        for bit in SetBits(live) {
            let cid_idx = base_cid | bit;
            let Some(&slot) = base.token_screen_slot.get(cid_idx) else {
                continue;
            };
            let Some(entry) = base.token_tree_screens.get(usize::from(slot)) else {
                continue;
            };
            let [m0, m1, m2, m3] = entry.mask;
            let failed = ((m0 & p0) | (m1 & p1) | (m2 & p2) | (m3 & p3)) != 0
                || matches!(
                    entry.adj_tok,
                    RequiredAdjacentToken::Kind(adj_kind)
                        if ctx.adjacent_tokens[adj_kind] == Flag::Lowered
                )
                || (entry.has_extra == Flag::Raised
                    && self
                        .program
                        .body
                        .clauses
                        .get(cid_idx)
                        .is_some_and(|clause| {
                            TreeKindMasks::extra_token_failed(clause, ctx.present_tokens)
                                == Flag::Raised
                        }));
            if failed {
                rejected |= 1_u64 << bit;
                if let Some(flag) = self.scratch.admitted.get_mut(cid_idx) {
                    *flag = Flag::Lowered;
                }
            }
        }
        if rejected != 0
            && let Some(word_mut) = self.scratch.admitted_bits.get_mut(word_idx)
        {
            word_mut.0 &= !rejected;
        }
    }

    /// Evaluate all set bits in one 64-bit per-kind token-screen word, clearing rejected clauses in `self.scratch`.
    #[inline]
    fn screen_token_per_kind_word<T>(
        &mut self,
        tree: &T,
        tree_masks: &TreeKindMasks,
        word_idx: usize,
        live: u64,
    ) where
        T: SyntaxTreeServicePort,
    {
        let mut rejected = 0_u64;
        let base_cid = word_idx << 6_u32;
        for bit in SetBits(live) {
            let cid_idx = base_cid | bit;
            if self
                .program
                .body
                .clauses
                .get(cid_idx)
                .is_some_and(|clause| {
                    clause_passes_tree_kinds(tree, clause, tree_masks) == Flag::Lowered
                })
            {
                rejected |= 1_u64 << bit;
                if let Some(flag) = self.scratch.admitted.get_mut(cid_idx) {
                    *flag = Flag::Lowered;
                }
            }
        }
        if rejected != 0
            && let Some(word_mut) = self.scratch.admitted_bits.get_mut(word_idx)
        {
            word_mut.0 &= !rejected;
        }
    }
}

/// Test whether `clause`'s required node and token kinds are satisfied by `tree` and `masks`.
#[inline]
pub(super) fn clause_passes_tree_kinds<T>(
    tree: &T,
    clause: &CompiledClause,
    masks: &TreeKindMasks,
) -> Flag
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

/// Filter admitted clauses against the syntax tree's absent-node kind mask via bitset intersection.
pub(super) fn apply_node_tree_screens<T>(
    tree: &T,
    scratch: &mut ScreenWorkerScratch,
    program: &DirectProgram,
) where
    T: SyntaxTreeServicePort,
{
    let base = &program.body.base_admit;
    if base.node_tree_screens.is_empty() {
        return;
    }
    let AbsentNodeMask::Supported(absent_nodes) = tree.absent_node_mask() else {
        return;
    };
    if absent_nodes.as_ref().iter().all(|&word| word == 0) {
        return;
    }
    let &[a0, a1, a2, a3, ..] = absent_nodes.as_ref();
    let absent_quad = [a0, a1, a2, a3];
    let mut runner = TreeScreenRunner { scratch, program };
    for (word_idx, &screen_mask) in base.node_screen_bits.iter().enumerate() {
        let Some(admit_word) = runner.scratch.admitted_bits.get(word_idx) else {
            break;
        };
        let live = admit_word.0 & screen_mask;
        if live != 0 {
            runner.screen_node_word(absent_nodes, absent_quad, word_idx, live);
        }
    }
}

/// Filter admitted clauses against the syntax tree's present and adjacent token kind masks,
/// returning the queried `TokenKindMasks` snapshot for reuse by `build_token_root_plan`.
pub(super) fn apply_token_tree_screens<T>(
    tree: &T,
    scratch: &mut ScreenWorkerScratch,
    program: &DirectProgram,
) -> TokenKindMasks
where
    T: SyntaxTreeServicePort,
{
    if scratch.needs_tokens == Flag::Lowered {
        return TokenKindMasks::UNSUPPORTED;
    }
    let token_masks = tree.token_kind_masks();
    let base = &program.body.base_admit;
    if base.token_tree_screens.is_empty() {
        return token_masks;
    }
    let mut runner = TreeScreenRunner { scratch, program };
    if token_masks.availability == MaskAvailability::Supported {
        let &[p0, p1, p2, p3, ..] = token_masks.present.as_ref();
        let ctx = BulkTokenScreenCtx {
            missing_quad: [!p0, !p1, !p2, !p3],
            present_tokens: token_masks.present,
            adjacent_tokens: token_masks.adjacent,
        };
        for (word_idx, &screen_mask) in base.token_screen_bits.iter().enumerate() {
            let Some(admit_word) = runner.scratch.admitted_bits.get(word_idx) else {
                break;
            };
            let live = admit_word.0 & screen_mask;
            if live != 0 {
                runner.screen_token_bulk_word(&ctx, word_idx, live);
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
        for (word_idx, &screen_mask) in base.token_screen_bits.iter().enumerate() {
            let Some(admit_word) = runner.scratch.admitted_bits.get(word_idx) else {
                break;
            };
            let live = admit_word.0 & screen_mask;
            if live != 0 {
                runner.screen_token_per_kind_word(tree, &tree_masks, word_idx, live);
            }
        }
    }
    token_masks
}

/// Filter admitted clauses against `tree.semantic_summary()` only when either:
/// 1. At least one `binding_root_clause` is currently admitted (so `semantic_summary()` gates
///    `binding_nodes` calls), OR
/// 2. At least one preorder AST clause is admitted and ALL admitted preorder AST clauses require
///    a non-empty semantic summary mask (so a lowered summary bit can skip the entire AST walk).
///
/// Otherwise leaves `last_semantic_summary = FileSemanticSummary::Unsupported` so semantic analysis
/// stays strictly lazy on demand.
///
/// Returns `Flag::Raised` iff at least one admitted clause was deactivated by `semantic_summary()`.
pub(super) fn apply_semantic_summary_screens<T>(
    tree: &T,
    scratch: &mut ScreenWorkerScratch,
    program: &DirectProgram,
) -> Flag
where
    T: SyntaxTreeServicePort,
{
    if program.body.any_semantic_summary == Flag::Lowered
        && program.body.binding_root_clauses.is_empty()
    {
        scratch.last_semantic_summary = FileSemanticSummary::Unsupported;
        return Flag::Lowered;
    }
    let base = &program.body.base_admit;
    let mut any_br = Flag::Lowered;
    let mut any_ast = Flag::Lowered;
    let mut any_non_sem_ast = Flag::Lowered;
    for (word_idx, &admit) in scratch.admitted_bits.iter().enumerate() {
        let br = base.binding_root_bits.get(word_idx).copied().unwrap_or(0);
        if (admit.0 & br) != 0 {
            any_br = Flag::Raised;
            break;
        }
        let ast = base.ast_clause_bits.get(word_idx).copied().unwrap_or(0);
        let live_ast = admit.0 & ast;
        if live_ast != 0 {
            any_ast = Flag::Raised;
            let sem = base
                .semantic_screen_bits
                .get(word_idx)
                .copied()
                .unwrap_or(0);
            if (live_ast & !sem) != 0 {
                any_non_sem_ast = Flag::Raised;
            }
        }
    }
    let should_query =
        any_br == Flag::Raised || (any_ast == Flag::Raised && any_non_sem_ast == Flag::Lowered);
    if !should_query {
        scratch.last_semantic_summary = FileSemanticSummary::Unsupported;
        return Flag::Lowered;
    }
    let summary_state = tree.semantic_summary();
    scratch.last_semantic_summary = summary_state;
    let FileSemanticSummary::Supported(summary) = summary_state else {
        return Flag::Lowered;
    };
    let mut deactivated_any = Flag::Lowered;
    for (word_idx, &sem_mask) in base.semantic_screen_bits.iter().enumerate() {
        let Some(admit_word) = scratch.admitted_bits.get(word_idx) else {
            break;
        };
        let live = admit_word.0 & sem_mask;
        if live == 0 {
            continue;
        }
        let mut rejected = 0_u64;
        let base_cid = word_idx << 6_u32;
        for bit in SetBits(live) {
            let cid_idx = base_cid | bit;
            if let Some(clause) = program.body.clauses.get(cid_idx)
                && summary.contains(clause.required_semantic) == Flag::Lowered
            {
                rejected |= 1_u64 << bit;
                if let Some(flag) = scratch.admitted.get_mut(cid_idx) {
                    *flag = Flag::Lowered;
                }
            }
        }
        if rejected != 0 {
            deactivated_any = Flag::Raised;
            if let Some(word_mut) = scratch.admitted_bits.get_mut(word_idx) {
                word_mut.0 &= !rejected;
            }
        }
    }
    deactivated_any
}

/// Filter admitted clauses against a rejected file's `LexicalFileServicePort` token-kind masks.
pub(super) fn apply_lexical_token_screens<L>(
    lexical: &L,
    scratch: &mut ScreenWorkerScratch,
    program: &DirectProgram,
) -> TokenKindMasks
where
    L: LexicalFileServicePort,
{
    if scratch.needs_tokens == Flag::Lowered {
        return TokenKindMasks::UNSUPPORTED;
    }
    let token_masks = lexical.token_kind_masks();
    let base = &program.body.base_admit;
    if base.token_tree_screens.is_empty() {
        return token_masks;
    }
    if token_masks.availability == MaskAvailability::Supported {
        let &[p0, p1, p2, p3, ..] = token_masks.present.as_ref();
        let ctx = BulkTokenScreenCtx {
            missing_quad: [!p0, !p1, !p2, !p3],
            present_tokens: token_masks.present,
            adjacent_tokens: token_masks.adjacent,
        };
        let mut runner = TreeScreenRunner { scratch, program };
        for (word_idx, &screen_mask) in base.token_screen_bits.iter().enumerate() {
            let Some(admit_word) = runner.scratch.admitted_bits.get(word_idx) else {
                break;
            };
            let live = admit_word.0 & screen_mask;
            if live != 0 {
                runner.screen_token_bulk_word(&ctx, word_idx, live);
            }
        }
    } else {
        for (word_idx, &screen_mask) in base.token_screen_bits.iter().enumerate() {
            let Some(admit_word) = scratch.admitted_bits.get(word_idx) else {
                break;
            };
            let live = admit_word.0 & screen_mask;
            if live == 0 {
                continue;
            }
            let mut rejected = 0_u64;
            let base_cid = word_idx << 6_u32;
            for bit in SetBits(live) {
                let cid_idx = base_cid | bit;
                let Some(clause) = program.body.clauses.get(cid_idx) else {
                    continue;
                };
                let mut ok = Flag::Raised;
                if clause.req_token_mask_any == Flag::Raised {
                    'words: for (w, &word) in clause.req_token_mask.as_ref().iter().enumerate() {
                        if word != 0 {
                            for bit_idx in SetBits(word) {
                                let kind =
                                    KindBits(u16::try_from((w << 6_u32) | bit_idx).unwrap_or(0));
                                if lexical.has_token_kind(kind) == Flag::Lowered {
                                    ok = Flag::Lowered;
                                    break 'words;
                                }
                            }
                        }
                    }
                }
                if ok == Flag::Raised {
                    for group in &clause.required_token_kinds {
                        if !group
                            .iter()
                            .any(|&kind| lexical.has_token_kind(kind) == Flag::Raised)
                        {
                            ok = Flag::Lowered;
                            break;
                        }
                    }
                }
                if ok == Flag::Raised
                    && let RequiredAdjacentToken::Kind(adj_kind) = clause.required_adj_token_kind
                    && lexical.has_token_kind(adj_kind) == Flag::Lowered
                {
                    ok = Flag::Lowered;
                }
                if ok == Flag::Lowered {
                    rejected |= 1_u64 << bit;
                    if let Some(flag) = scratch.admitted.get_mut(cid_idx) {
                        *flag = Flag::Lowered;
                    }
                }
            }
            if rejected != 0
                && let Some(word_mut) = scratch.admitted_bits.get_mut(word_idx)
            {
                word_mut.0 &= !rejected;
            }
        }
    }
    token_masks
}
