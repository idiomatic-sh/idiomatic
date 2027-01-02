//! Unified post-parse node-kind, token-kind, and semantic-summary tree screen filters.

use super::super::types::{
    RawBitMask, ScreenWorkerScratch, TablePrepareCtx, TreeKindMasks, WordIndex,
};
use crate::direct_match::concepts::program_ir::schema::TokenRootPresence;
use crate::direct_match::concepts::vm_ir::schema::{ClauseId, RequiredAdjacentToken};
use crate::direct_match::schema::{CompiledClause, DirectProgram};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, FileSemanticSummary, KindMask, MaskAvailability, SemanticSummaryMask,
    TokenKindMasks,
};
use ryo_language::{Flag, KindBits};

/// Bit shift converting a word index into its base clause or kind index.
const WORD_SHIFT: u32 = 6;

/// Test whether any kind in `kinds` is raised in `mask`.
#[inline]
pub(super) fn any_kind_in_mask(kinds: &[KindBits], mask: KindMask) -> Flag {
    for &kind in kinds {
        if mask[kind] == Flag::Raised {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Test whether every kind in `kinds` is raised in `mask`.
#[inline]
fn all_kinds_in_mask(kinds: &[KindBits], mask: KindMask) -> Flag {
    for &kind in kinds {
        if mask[kind] == Flag::Lowered {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Test whether `summary` satisfies `required` semantic summary bits.
#[inline]
fn summary_contains_required(summary: SemanticSummaryMask, required: SemanticSummaryMask) -> Flag {
    if (summary & required) == required {
        Flag::Raised
    } else {
        Flag::Lowered
    }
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

/// Collect all token kinds referenced by `clause`'s token-tree screen requirements.
fn clause_required_token_kinds(clause: &CompiledClause) -> KindMask {
    let mut out = if clause.req_token_mask_any == Flag::Raised {
        clause.req_token_mask
    } else {
        KindMask::EMPTY
    };
    for group in &clause.required_token_kinds {
        out.extend(group.iter().copied());
    }
    if let RequiredAdjacentToken::Kind(adj_kind) = clause.required_adj_token_kind {
        out.extend([adj_kind]);
    }
    out
}

/// Test whether `clause`'s required token masks pass against `token_masks`.
#[inline]
fn clause_passes_token_masks(clause: &CompiledClause, token_masks: TokenKindMasks) -> Flag {
    if clause.req_token_mask_any == Flag::Raised {
        for (&required, &avail) in clause
            .req_token_mask
            .as_ref()
            .iter()
            .zip(token_masks.present.as_ref())
        {
            if (required & !avail) != 0 {
                return Flag::Lowered;
            }
        }
    }
    for group in &clause.required_token_kinds {
        if any_kind_in_mask(group, token_masks.present) == Flag::Lowered {
            return Flag::Lowered;
        }
    }
    if let RequiredAdjacentToken::Kind(adj_kind) = clause.required_adj_token_kind
        && token_masks.adjacent[adj_kind] == Flag::Lowered
    {
        return Flag::Lowered;
    }
    Flag::Raised
}

/// Test whether `clause`'s required node/token masks pass against bulk `masks`.
#[inline]
fn clause_passes_bulk_masks(clause: &CompiledClause, masks: &TreeKindMasks) -> Flag {
    if masks.check_nodes == Flag::Raised {
        if clause.req_node_mask_any == Flag::Raised {
            for (&left, &right) in clause
                .req_node_mask
                .as_ref()
                .iter()
                .zip(masks.absent_nodes.as_ref())
            {
                if (left & right) != 0 {
                    return Flag::Lowered;
                }
            }
        }
        for group in &clause.required_node_kinds {
            if all_kinds_in_mask(group, masks.absent_nodes) == Flag::Raised {
                return Flag::Lowered;
            }
        }
    }
    if masks.check_tokens == Flag::Raised && masks.has_token_mask == Flag::Raised {
        if clause.req_token_mask_any == Flag::Raised {
            for (&required, &avail) in clause
                .req_token_mask
                .as_ref()
                .iter()
                .zip(masks.present_tokens.as_ref())
            {
                if (required & !avail) != 0 {
                    return Flag::Lowered;
                }
            }
        }
        for group in &clause.required_token_kinds {
            if any_kind_in_mask(group, masks.present_tokens) == Flag::Lowered {
                return Flag::Lowered;
            }
        }
        if let RequiredAdjacentToken::Kind(adj_kind) = clause.required_adj_token_kind
            && masks.adjacent_tokens[adj_kind] == Flag::Lowered
        {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

impl ScreenWorkerScratch {
    /// Collect all token kinds required by live clauses in one 64-bit `token_screen_bits` word.
    fn collect_lexical_word_kinds(
        &self,
        program: &DirectProgram,
        word_idx: WordIndex,
        live: RawBitMask,
    ) -> KindMask {
        let mut out = KindMask::EMPTY;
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
        let mut out = KindMask::EMPTY;
        let base = &program.body.base_admit;
        if self.needs_tokens == Flag::Raised {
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
            if self.bit_is_set(cid) == Flag::Raised
                && let Some(clause) = program.body.clauses.get(cid.0)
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

    /// Filter live clauses in one 64-bit word against lexical `token_masks`.
    #[inline]
    fn screen_lexical_token_word(
        &mut self,
        program: &DirectProgram,
        token_masks: TokenKindMasks,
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
            if program
                .body
                .clauses
                .get(base_cid | bit)
                .is_some_and(|clause| {
                    clause_passes_token_masks(clause, token_masks) == Flag::Lowered
                })
            {
                rejected |= 1_u64 << bit;
            }
        }
        if rejected != 0
            && let Some(word_mut) = self.admitted_bits.get_mut(word_idx.0)
        {
            word_mut.0 &= !rejected;
        }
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
        for (word_idx, &screen_mask) in base.token_screen_bits.iter().enumerate() {
            let Some(admit_word) = self.admitted_bits.get(word_idx) else {
                break;
            };
            let live = admit_word.0 & screen_mask;
            if live != 0 {
                self.screen_lexical_token_word(
                    program,
                    token_masks,
                    WordIndex(word_idx),
                    RawBitMask(live),
                );
            }
        }
    }

    /// Evaluate all set bits in one 64-bit semantic-screen word, clearing rejected clauses in `admitted_bits`.
    #[inline]
    fn screen_semantic_word(
        &mut self,
        program: &DirectProgram,
        summary: SemanticSummaryMask,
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
            if let Some(clause) = program.body.clauses.get(base_cid | bit)
                && summary_contains_required(summary, clause.required_semantic) == Flag::Lowered
            {
                rejected |= 1_u64 << bit;
            }
        }
        if rejected != 0
            && let Some(word_mut) = self.admitted_bits.get_mut(word_idx.0)
        {
            word_mut.0 &= !rejected;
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

    /// Test whether `clause`'s required node and token kinds are satisfied by `self.tree` and `masks`.
    #[inline]
    pub(super) fn clause_passes_tree_kinds(
        &self,
        clause: &CompiledClause,
        masks: &TreeKindMasks,
    ) -> Flag {
        if clause_passes_bulk_masks(clause, masks) == Flag::Lowered {
            return Flag::Lowered;
        }
        if masks.check_tokens == Flag::Raised && masks.has_token_mask == Flag::Lowered {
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
        Flag::Raised
    }

    /// Evaluate all live clauses in one 64-bit word against `masks` and per-kind `self.tree` lookups.
    #[inline]
    fn screen_kind_word(
        &mut self,
        program: &DirectProgram,
        masks: &TreeKindMasks,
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
            if program
                .body
                .clauses
                .get(base_cid | bit)
                .is_some_and(|clause| self.clause_passes_tree_kinds(clause, masks) == Flag::Lowered)
            {
                rejected |= 1_u64 << bit;
            }
        }
        if rejected != 0
            && let Some(word_mut) = self.scratch.admitted_bits.get_mut(word_idx.0)
        {
            word_mut.0 &= !rejected;
        }
    }

    /// Unified post-parse kind-mask screening pass filtering `admitted_bits` over `node_screen_bits` and `token_screen_bits`.
    pub(super) fn apply_post_parse_kind_screens(
        &mut self,
        program: &DirectProgram,
    ) -> TokenKindMasks {
        let base = &program.body.base_admit;
        let (check_nodes, absent_nodes) = match self.tree.absent_node_mask() {
            AbsentNodeMask::Supported(mask) if mask.as_ref().iter().any(|&word| word != 0) => {
                (Flag::Raised, mask)
            }
            AbsentNodeMask::Supported(_) | AbsentNodeMask::Unsupported => {
                (Flag::Lowered, KindMask::EMPTY)
            }
        };
        let token_masks = if self.scratch.needs_tokens == Flag::Raised {
            self.tree.token_kind_masks()
        } else {
            TokenKindMasks::UNSUPPORTED
        };
        let has_token_mask = if token_masks.availability == MaskAvailability::Supported {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let check_tokens = self.scratch.needs_tokens;
        let masks = TreeKindMasks {
            check_nodes,
            absent_nodes,
            check_tokens,
            has_token_mask,
            present_tokens: token_masks.present,
            adjacent_tokens: token_masks.adjacent,
        };
        if check_nodes == Flag::Lowered && check_tokens == Flag::Lowered {
            return token_masks;
        }
        let word_len = self.scratch.admitted_bits.len();
        for word_idx in 0..word_len {
            let Some(&admit_word) = self.scratch.admitted_bits.get(word_idx) else {
                break;
            };
            let nmask = if check_nodes == Flag::Raised {
                match base.node_screen_bits.get(word_idx) {
                    Some(&word) => word,
                    None => 0_u64,
                }
            } else {
                0_u64
            };
            let tmask = if check_tokens == Flag::Raised {
                match base.token_screen_bits.get(word_idx) {
                    Some(&word) => word,
                    None => 0_u64,
                }
            } else {
                0_u64
            };
            let live = admit_word.0 & (nmask | tmask);
            if live != 0 {
                self.screen_kind_word(program, &masks, WordIndex(word_idx), RawBitMask(live));
            }
        }
        token_masks
    }

    /// Filter admitted clauses against `self.tree.semantic_summary()` strictly when demand holds.
    pub(super) fn apply_semantic_summary_screens(&mut self, program: &DirectProgram) {
        if program.body.any_semantic_summary == Flag::Lowered
            && program.body.binding_root_clauses.is_empty()
        {
            self.scratch.last_semantic_summary = FileSemanticSummary::Unsupported;
            return;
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
            return;
        }
        let summary_state = self.tree.semantic_summary();
        self.scratch.last_semantic_summary = summary_state;
        let FileSemanticSummary::Supported(summary) = summary_state else {
            return;
        };
        let scratch = &mut *self.scratch;
        for (word_idx, &sem_mask) in base.semantic_screen_bits.iter().enumerate() {
            let Some(admit_word) = scratch.admitted_bits.get(word_idx) else {
                break;
            };
            let live = admit_word.0 & sem_mask;
            if live != 0 {
                scratch.screen_semantic_word(
                    program,
                    summary,
                    WordIndex(word_idx),
                    RawBitMask(live),
                );
            }
        }
    }

    /// Test whether clause `cid` is set in `self.scratch.exclude_admitted_bits`.
    #[inline]
    pub(super) fn exclude_bit_is_set(&self, cid: ClauseId) -> Flag {
        if self
            .scratch
            .exclude_admitted_bits
            .get(cid.0 >> WORD_SHIFT)
            .is_some_and(|word| (word.0 & (1_u64 << (cid.0 & 63_usize))) != 0)
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}
