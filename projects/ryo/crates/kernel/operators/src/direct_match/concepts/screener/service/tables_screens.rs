//! Post-parse node-kind and token-kind tree screen filters for `ScreenerService`.

use super::super::types::{
    BulkTokenScreenCtx, RawBitMask, ScreenWorkerScratch, SwarQuad, TablePrepareCtx, TreeKindMasks,
    WordIndex,
};
use crate::direct_match::concepts::program_ir::schema::TokenRootPresence;
use crate::direct_match::concepts::vm_ir::schema::RequiredAdjacentToken;
use crate::direct_match::schema::{CompiledClause, DirectProgram};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{
    UNSUPPORTED_TOKEN_KIND_MASKS,
    EMPTY_KIND_MASK,
    AbsentNodeMask, FileSemanticSummary, KindMask, MaskAvailability, SemanticSummaryMask,
    TokenKindMasks,
};
use ryo_language::{Flag, KindBits};

/// Bit shift converting a word index into its base clause or kind index.
const WORD_SHIFT: u32 = 6;
/// Number of leading `KindMask` words checked inline via fast 4-word unrolled quad.
const FAST_QUAD_WORDS: usize = 4;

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

/// Check upper-word (`>= 4`) node-mask intersections and disjunction groups for `clause`.
#[inline]
fn extra_node_failed(clause: &CompiledClause, absent_nodes: KindMask) -> Flag {
    let clause_words = clause.req_node_mask.as_ref();
    let absent_words = absent_nodes.as_ref();
    if let Some((lhs, rhs)) = clause_words
        .get(FAST_QUAD_WORDS..)
        .zip(absent_words.get(FAST_QUAD_WORDS..))
    {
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
    if let Some((lhs, rhs)) = clause_words
        .get(FAST_QUAD_WORDS..)
        .zip(present_words.get(FAST_QUAD_WORDS..))
    {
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

/// Test whether `summary` satisfies `required` semantic summary bits.
#[inline]
fn summary_contains_required(summary: SemanticSummaryMask, required: SemanticSummaryMask) -> Flag {
    if (summary.0 & required.0) == required.0 {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Collect all token kinds referenced by `clause`'s token-tree screen requirements.
fn clause_required_token_kinds(clause: &CompiledClause) -> KindMask {
    let mut out = if clause.req_token_mask_any == Flag::Raised {
        clause.req_token_mask
    } else {
        EMPTY_KIND_MASK
    };
    for group in &clause.required_token_kinds {
        out.extend(group.iter().copied());
    }
    if let RequiredAdjacentToken::Kind(adj_kind) = clause.required_adj_token_kind {
        out.extend([adj_kind]);
    }
    out
}

/// Set all `KindBits` corresponding to raised bits in `word` at `word_idx` inside `out`.
#[inline]
fn extend_mask_from_word(mut out: KindMask, word_idx: WordIndex, word: RawBitMask) -> KindMask {
    let mut rem = word.0;
    for _ in 0..u64::BITS {
        if rem == 0 {
            break;
        }
        let Ok(bit) = usize::try_from(rem.trailing_zeros()) else {
            break;
        };
        rem &= rem - 1;
        if let Ok(raw_kind) = u16::try_from((word_idx.0 << WORD_SHIFT) | bit) {
            out.extend([KindBits(raw_kind)]);
        }
    }
    out
}

/// Bitwise-OR `rhs` into `lhs` across all `KindMask` words, returning the merged mask.
pub(super) fn union_kind_masks(lhs: KindMask, rhs: KindMask) -> KindMask {
    let mut out = lhs;
    for (word_idx, &word) in rhs.as_ref().iter().enumerate() {
        if word != 0 {
            out = extend_mask_from_word(out, WordIndex(word_idx), RawBitMask(word));
        }
    }
    out
}

impl ScreenWorkerScratch {
    /// Evaluate all set bits in one 64-bit node-screen word, clearing rejected clauses in `self`.
    #[inline]
    fn screen_node_word(
        &mut self,
        program: &DirectProgram,
        absent_nodes: KindMask,
        absent_quad: SwarQuad,
        word_idx: WordIndex,
        live: RawBitMask,
    ) {
        let base = &program.body.base_admit;
        let SwarQuad([a0, a1, a2, a3]) = absent_quad;
        let mut rejected = 0_u64;
        let base_cid = word_idx.0 << WORD_SHIFT;
        let mut rem = live.0;
        while rem != 0 {
            let Ok(bit) = usize::try_from(rem.trailing_zeros()) else {
                break;
            };
            rem &= rem - 1;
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
                    && program.body.clauses.get(cid_idx).is_some_and(|clause| {
                        extra_node_failed(clause, absent_nodes) == Flag::Raised
                    }));
            if failed {
                rejected |= 1_u64 << bit;
                if let Some(flag) = self.admitted.get_mut(cid_idx) {
                    *flag = Flag::Lowered;
                }
            }
        }
        if rejected != 0
            && let Some(word_mut) = self.admitted_bits.get_mut(word_idx.0)
        {
            word_mut.0 &= !rejected;
        }
    }

    /// Evaluate all set bits in one 64-bit bulk token-screen word, clearing rejected clauses in `self`.
    #[inline]
    fn screen_token_bulk_word(
        &mut self,
        program: &DirectProgram,
        ctx: &BulkTokenScreenCtx,
        word_idx: WordIndex,
        live: RawBitMask,
    ) {
        let base = &program.body.base_admit;
        let SwarQuad([p0, p1, p2, p3]) = ctx.missing_quad;
        let mut rejected = 0_u64;
        let base_cid = word_idx.0 << WORD_SHIFT;
        let mut rem = live.0;
        while rem != 0 {
            let Ok(bit) = usize::try_from(rem.trailing_zeros()) else {
                break;
            };
            rem &= rem - 1;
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
                    && program.body.clauses.get(cid_idx).is_some_and(|clause| {
                        extra_token_failed(clause, ctx.present_tokens) == Flag::Raised
                    }));
            if failed {
                rejected |= 1_u64 << bit;
                if let Some(flag) = self.admitted.get_mut(cid_idx) {
                    *flag = Flag::Lowered;
                }
            }
        }
        if rejected != 0
            && let Some(word_mut) = self.admitted_bits.get_mut(word_idx.0)
        {
            word_mut.0 &= !rejected;
        }
    }

    /// Evaluate all set bits in one 64-bit semantic-screen word, returning whether any clause failed.
    #[inline]
    fn screen_semantic_word(
        &mut self,
        program: &DirectProgram,
        summary: SemanticSummaryMask,
        word_idx: WordIndex,
        live: RawBitMask,
    ) -> Flag {
        let mut rejected = 0_u64;
        let base_cid = word_idx.0 << WORD_SHIFT;
        let mut rem = live.0;
        while rem != 0 {
            let Ok(bit) = usize::try_from(rem.trailing_zeros()) else {
                break;
            };
            rem &= rem - 1;
            let cid_idx = base_cid | bit;
            if let Some(clause) = program.body.clauses.get(cid_idx)
                && summary_contains_required(summary, clause.required_semantic) == Flag::Lowered
            {
                rejected |= 1_u64 << bit;
                if let Some(flag) = self.admitted.get_mut(cid_idx) {
                    *flag = Flag::Lowered;
                }
            }
        }
        if rejected != 0 {
            if let Some(word_mut) = self.admitted_bits.get_mut(word_idx.0) {
                word_mut.0 &= !rejected;
            }
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Collect all token kinds required by live clauses in one 64-bit `token_screen_bits` word.
    fn collect_lexical_word_kinds(
        &self,
        program: &DirectProgram,
        word_idx: WordIndex,
        live: RawBitMask,
    ) -> KindMask {
        let mut out = EMPTY_KIND_MASK;
        let base_cid = word_idx.0 << WORD_SHIFT;
        let mut rem = live.0;
        for _ in 0..u64::BITS {
            if rem == 0 {
                break;
            }
            let Ok(bit) = usize::try_from(rem.trailing_zeros()) else {
                break;
            };
            rem &= rem - 1;
            if let Some(clause) = program.body.clauses.get(base_cid | bit) {
                out = union_kind_masks(out, clause_required_token_kinds(clause));
            }
        }
        out
    }

    /// Collect the union of token kinds needed by admitted clauses when `LexicalFileServicePort` lacks bulk masks.
    pub(super) fn collect_lexical_query_kinds(&self, program: &DirectProgram) -> KindMask {
        let mut out = EMPTY_KIND_MASK;
        let base = &program.body.base_admit;
        if self.needs_tokens == Flag::Raised && !base.token_tree_screens.is_empty() {
            for (word_idx, &screen_mask) in base.token_screen_bits.iter().enumerate() {
                let Some(admit_word) = self.admitted_bits.get(word_idx) else {
                    break;
                };
                let live = admit_word.0 & screen_mask;
                if live != 0 {
                    let word_kinds = self.collect_lexical_word_kinds(
                        program,
                        WordIndex(word_idx),
                        RawBitMask(live),
                    );
                    out = union_kind_masks(out, word_kinds);
                }
            }
        }
        for &cid in &program.body.token_root_clauses {
            if self.admitted.get(cid.0) != Some(&Flag::Raised) {
                continue;
            }
            if let Some(clause) = program.body.clauses.get(cid.0)
                && program
                    .body
                    .syntax_independent_rules
                    .get(clause.rule.0)
                    .copied()
                    == Some(Flag::Raised)
                && let TokenRootPresence::Token(tr) = &clause.token_root
            {
                out.extend(tr.kinds.iter().copied());
            }
        }
        out
    }

    /// Filter admitted clauses against resolved lexical token-kind masks.
    pub(super) fn apply_lexical_token_screens_with_masks(
        &mut self,
        program: &DirectProgram,
        token_masks: TokenKindMasks,
    ) {
        if self.needs_tokens == Flag::Lowered {
            return;
        }
        let base = &program.body.base_admit;
        if base.token_tree_screens.is_empty() {
            return;
        }
        let &[p0, p1, p2, p3, ..] = token_masks.present.as_ref();
        let ctx = BulkTokenScreenCtx {
            missing_quad: SwarQuad([!p0, !p1, !p2, !p3]),
            present_tokens: token_masks.present,
            adjacent_tokens: token_masks.adjacent,
        };
        for (word_idx, &screen_mask) in base.token_screen_bits.iter().enumerate() {
            let Some(admit_word) = self.admitted_bits.get(word_idx) else {
                break;
            };
            let live = admit_word.0 & screen_mask;
            if live != 0 {
                self.screen_token_bulk_word(program, &ctx, WordIndex(word_idx), RawBitMask(live));
            }
        }
    }
}

impl<T: SyntaxTreeServicePort> TablePrepareCtx<'_, T> {
    /// Test whether `sem_summary` is `Supported` and lacks `required`.
    #[inline]
    pub(super) fn summary_rejects_clause(
        &self,
        sem_summary: FileSemanticSummary,
        required: SemanticSummaryMask,
    ) -> Flag {
        if let FileSemanticSummary::Supported(summary) = sem_summary
            && summary_contains_required(summary, required) == Flag::Lowered
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Test whether any kind in `group` exists in `self.tree` via direct token lookup.
    #[inline]
    fn group_any_tree_token(&self, group: &[KindBits]) -> Flag {
        for &kind in group {
            if self.tree.has_token_kind(kind) == Flag::Raised {
                return Flag::Raised;
            }
        }
        Flag::Lowered
    }

    /// Test whether every token kind bit set in `bits` (at `word_idx`) is present in `self.tree`.
    #[inline]
    fn word_tokens_present(&self, word_idx: WordIndex, bits: RawBitMask) -> Flag {
        let mut rem = bits.0;
        for _ in 0..u64::BITS {
            if rem == 0 {
                break;
            }
            let Ok(bit) = usize::try_from(rem.trailing_zeros()) else {
                break;
            };
            rem &= rem - 1;
            let Ok(raw_kind) = u16::try_from((word_idx.0 << WORD_SHIFT) | bit) else {
                return Flag::Lowered;
            };
            if self.tree.has_token_kind(KindBits(raw_kind)) == Flag::Lowered {
                return Flag::Lowered;
            }
        }
        Flag::Raised
    }

    /// Test whether `clause`'s required node and token kinds are satisfied by `self.tree` and `masks`.
    #[inline]
    pub(super) fn clause_passes_tree_kinds(
        &self,
        clause: &CompiledClause,
        masks: &TreeKindMasks,
    ) -> Flag {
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
                        if word != 0
                            && self.word_tokens_present(WordIndex(word_idx), RawBitMask(word))
                                == Flag::Lowered
                        {
                            return Flag::Lowered;
                        }
                    }
                }
                for group in &clause.required_token_kinds {
                    if self.group_any_tree_token(group) == Flag::Lowered {
                        return Flag::Lowered;
                    }
                }
                if let RequiredAdjacentToken::Kind(adj_kind) = clause.required_adj_token_kind
                    && self.tree.has_token_kind(adj_kind) == Flag::Lowered
                {
                    return Flag::Lowered;
                }
            }
        }
        Flag::Raised
    }

    /// Evaluate all set bits in one 64-bit per-kind token-screen word, clearing rejected clauses.
    #[inline]
    fn screen_token_per_kind_word(
        &mut self,
        program: &DirectProgram,
        tree_masks: &TreeKindMasks,
        word_idx: WordIndex,
        live: RawBitMask,
    ) {
        let mut rejected = 0_u64;
        let base_cid = word_idx.0 << WORD_SHIFT;
        let mut rem = live.0;
        for _ in 0..u64::BITS {
            if rem == 0 {
                break;
            }
            let Ok(bit) = usize::try_from(rem.trailing_zeros()) else {
                break;
            };
            rem &= rem - 1;
            let cid_idx = base_cid | bit;
            if program.body.clauses.get(cid_idx).is_some_and(|clause| {
                self.clause_passes_tree_kinds(clause, tree_masks) == Flag::Lowered
            }) {
                rejected |= 1_u64 << bit;
                if let Some(flag) = self.scratch.admitted.get_mut(cid_idx) {
                    *flag = Flag::Lowered;
                }
            }
        }
        if rejected != 0
            && let Some(word_mut) = self.scratch.admitted_bits.get_mut(word_idx.0)
        {
            word_mut.0 &= !rejected;
        }
    }

    /// Filter admitted clauses against `self.tree`'s absent-node kind mask via bitset intersection.
    pub(super) fn apply_node_tree_screens(&mut self, program: &DirectProgram) {
        let base = &program.body.base_admit;
        if base.node_tree_screens.is_empty() {
            return;
        }
        let AbsentNodeMask::Supported(absent_nodes) = self.tree.absent_node_mask() else {
            return;
        };
        if absent_nodes.as_ref().iter().all(|&word| word == 0) {
            return;
        }
        let &[a0, a1, a2, a3, ..] = absent_nodes.as_ref();
        let absent_quad = SwarQuad([a0, a1, a2, a3]);
        let scratch = &mut *self.scratch;
        for (word_idx, &screen_mask) in base.node_screen_bits.iter().enumerate() {
            let Some(admit_word) = scratch.admitted_bits.get(word_idx) else {
                break;
            };
            let live = admit_word.0 & screen_mask;
            if live != 0 {
                scratch.screen_node_word(
                    program,
                    absent_nodes,
                    absent_quad,
                    WordIndex(word_idx),
                    RawBitMask(live),
                );
            }
        }
    }

    /// Filter admitted clauses against `self.tree`'s present and adjacent token kind masks.
    pub(super) fn apply_token_tree_screens(&mut self, program: &DirectProgram) -> TokenKindMasks {
        if self.scratch.needs_tokens == Flag::Lowered {
            return UNSUPPORTED_TOKEN_KIND_MASKS;
        }
        let token_masks = self.tree.token_kind_masks();
        let base = &program.body.base_admit;
        if base.token_tree_screens.is_empty() {
            return token_masks;
        }
        if token_masks.availability == MaskAvailability::Supported {
            let &[p0, p1, p2, p3, ..] = token_masks.present.as_ref();
            let ctx = BulkTokenScreenCtx {
                missing_quad: SwarQuad([!p0, !p1, !p2, !p3]),
                present_tokens: token_masks.present,
                adjacent_tokens: token_masks.adjacent,
            };
            let scratch = &mut *self.scratch;
            for (word_idx, &screen_mask) in base.token_screen_bits.iter().enumerate() {
                let Some(admit_word) = scratch.admitted_bits.get(word_idx) else {
                    break;
                };
                let live = admit_word.0 & screen_mask;
                if live != 0 {
                    scratch.screen_token_bulk_word(
                        program,
                        &ctx,
                        WordIndex(word_idx),
                        RawBitMask(live),
                    );
                }
            }
        } else {
            let tree_masks = TreeKindMasks {
                check_nodes: Flag::Lowered,
                absent_nodes: EMPTY_KIND_MASK,
                check_tokens: Flag::Raised,
                has_token_mask: Flag::Lowered,
                present_tokens: EMPTY_KIND_MASK,
                adjacent_tokens: EMPTY_KIND_MASK,
            };
            for (word_idx, &screen_mask) in base.token_screen_bits.iter().enumerate() {
                let Some(admit_word) = self.scratch.admitted_bits.get(word_idx) else {
                    break;
                };
                let live = admit_word.0 & screen_mask;
                if live != 0 {
                    self.screen_token_per_kind_word(
                        program,
                        &tree_masks,
                        WordIndex(word_idx),
                        RawBitMask(live),
                    );
                }
            }
        }
        token_masks
    }

    /// Filter admitted clauses against `self.tree.semantic_summary()` strictly when demand holds.
    pub(super) fn apply_semantic_summary_screens(&mut self, program: &DirectProgram) -> Flag {
        if program.body.any_semantic_summary == Flag::Lowered
            && program.body.binding_root_clauses.is_empty()
        {
            self.scratch.last_semantic_summary = FileSemanticSummary::Unsupported;
            return Flag::Lowered;
        }
        let base = &program.body.base_admit;
        let mut any_br = Flag::Lowered;
        let mut any_ast = Flag::Lowered;
        let mut any_non_sem_ast = Flag::Lowered;
        for (word_idx, &admit) in self.scratch.admitted_bits.iter().enumerate() {
            let br = match base.binding_root_bits.get(word_idx) {
                Some(&word) => word,
                None => 0_u64,
            };
            if (admit.0 & br) != 0 {
                any_br = Flag::Raised;
                break;
            }
            let ast = match base.ast_clause_bits.get(word_idx) {
                Some(&word) => word,
                None => 0_u64,
            };
            let live_ast = admit.0 & ast;
            if live_ast != 0 {
                any_ast = Flag::Raised;
                let sem = match base.semantic_screen_bits.get(word_idx) {
                    Some(&word) => word,
                    None => 0_u64,
                };
                if (live_ast & !sem) != 0 {
                    any_non_sem_ast = Flag::Raised;
                }
            }
        }
        let should_query =
            any_br == Flag::Raised || (any_ast == Flag::Raised && any_non_sem_ast == Flag::Lowered);
        if !should_query {
            self.scratch.last_semantic_summary = FileSemanticSummary::Unsupported;
            return Flag::Lowered;
        }
        let summary_state = self.tree.semantic_summary();
        self.scratch.last_semantic_summary = summary_state;
        let FileSemanticSummary::Supported(summary) = summary_state else {
            return Flag::Lowered;
        };
        let mut deactivated_any = Flag::Lowered;
        let scratch = &mut *self.scratch;
        for (word_idx, &sem_mask) in base.semantic_screen_bits.iter().enumerate() {
            let Some(admit_word) = scratch.admitted_bits.get(word_idx) else {
                break;
            };
            let live = admit_word.0 & sem_mask;
            if live != 0
                && scratch.screen_semantic_word(
                    program,
                    summary,
                    WordIndex(word_idx),
                    RawBitMask(live),
                ) == Flag::Raised
            {
                deactivated_any = Flag::Raised;
            }
        }
        deactivated_any
    }
}
