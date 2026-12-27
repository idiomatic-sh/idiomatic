//! Post-parse node-kind and token-kind tree screen filters for `ScreenerService`.

use crate::direct_match::concepts::screener::types::ScreenWorkerScratch;
use crate::direct_match::schema::internal::BaseAdmitState;
use crate::direct_match::schema::{CompiledClause, DirectProgram, RequiredAdjacentToken};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, KindMask, MaskAvailability, TokenKindMasks,
};
use ryo_language::{Flag, KindBits};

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

/// Test whether every token kind bit set in `bits` (at `word_idx`) is present in `tree`.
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

/// Evaluate all set bits in one 64-bit node-screen word, clearing rejected clauses in `scratch`.
#[inline]
fn screen_node_word(
    program: &DirectProgram,
    base: &BaseAdmitState,
    absent_nodes: KindMask,
    absent_quad: [u64; 4],
    word_idx: usize,
    mut live: u64,
    scratch: &mut ScreenWorkerScratch,
) {
    let [a0, a1, a2, a3] = absent_quad;
    let mut rejected = 0_u64;
    let base_cid = word_idx << 6_u32;
    while live != 0 {
        let Ok(bit) = usize::try_from(live.trailing_zeros()) else {
            break;
        };
        live &= live - 1;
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
                    extra_node_screen_failed(clause, absent_nodes) == Flag::Raised
                }));
        if failed {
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
    let absent_words = absent_nodes.as_ref();
    let absent_quad = [
        absent_words.first().copied().unwrap_or(0),
        absent_words.get(1).copied().unwrap_or(0),
        absent_words.get(2).copied().unwrap_or(0),
        absent_words.get(3).copied().unwrap_or(0),
    ];
    for (word_idx, &screen_mask) in base.node_screen_bits.iter().enumerate() {
        let Some(admit_word) = scratch.admitted_bits.get(word_idx) else {
            break;
        };
        let live = admit_word.0 & screen_mask;
        if live != 0 {
            screen_node_word(
                program,
                base,
                absent_nodes,
                absent_quad,
                word_idx,
                live,
                scratch,
            );
        }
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

/// Evaluate all set bits in one 64-bit bulk token-screen word, clearing rejected clauses in `scratch`.
#[inline]
fn screen_token_bulk_word(
    program: &DirectProgram,
    base: &BaseAdmitState,
    ctx: &BulkTokenScreenCtx,
    word_idx: usize,
    mut live: u64,
    scratch: &mut ScreenWorkerScratch,
) {
    let [p0, p1, p2, p3] = ctx.missing_quad;
    let mut rejected = 0_u64;
    let base_cid = word_idx << 6_u32;
    while live != 0 {
        let Ok(bit) = usize::try_from(live.trailing_zeros()) else {
            break;
        };
        live &= live - 1;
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
                    extra_token_screen_failed(clause, ctx.present_tokens) == Flag::Raised
                }));
        if failed {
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

/// Filter admitted clauses against bulk present and adjacent token kind masks.
fn apply_token_tree_screens_bulk(
    scratch: &mut ScreenWorkerScratch,
    program: &DirectProgram,
    present_tokens: KindMask,
    adjacent_tokens: KindMask,
) {
    let base = &program.body.base_admit;
    let present_words = present_tokens.as_ref();
    let ctx = BulkTokenScreenCtx {
        missing_quad: [
            !present_words.first().copied().unwrap_or(0),
            !present_words.get(1).copied().unwrap_or(0),
            !present_words.get(2).copied().unwrap_or(0),
            !present_words.get(3).copied().unwrap_or(0),
        ],
        present_tokens,
        adjacent_tokens,
    };
    for (word_idx, &screen_mask) in base.token_screen_bits.iter().enumerate() {
        let Some(admit_word) = scratch.admitted_bits.get(word_idx) else {
            break;
        };
        let live = admit_word.0 & screen_mask;
        if live != 0 {
            screen_token_bulk_word(program, base, &ctx, word_idx, live, scratch);
        }
    }
}

/// Evaluate all set bits in one 64-bit per-kind token-screen word, clearing rejected clauses in `scratch`.
#[inline]
fn screen_token_per_kind_word<T>(
    tree: &T,
    program: &DirectProgram,
    tree_masks: &TreeKindMasks,
    word_idx: usize,
    mut live: u64,
    scratch: &mut ScreenWorkerScratch,
) where
    T: SyntaxTreeServicePort,
{
    let mut rejected = 0_u64;
    let base_cid = word_idx << 6_u32;
    while live != 0 {
        let Ok(bit) = usize::try_from(live.trailing_zeros()) else {
            break;
        };
        live &= live - 1;
        let cid_idx = base_cid | bit;
        if program.body.clauses.get(cid_idx).is_some_and(|clause| {
            clause_passes_tree_kinds(tree, clause, tree_masks) == Flag::Lowered
        }) {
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

/// Filter admitted clauses via per-kind `tree.has_token_kind` queries when bulk masks are absent.
fn apply_token_tree_screens_per_kind<T>(
    tree: &T,
    scratch: &mut ScreenWorkerScratch,
    program: &DirectProgram,
) where
    T: SyntaxTreeServicePort,
{
    let base = &program.body.base_admit;
    let tree_masks = TreeKindMasks {
        check_nodes: Flag::Lowered,
        absent_nodes: KindMask::EMPTY,
        check_tokens: Flag::Raised,
        has_token_mask: Flag::Lowered,
        present_tokens: KindMask::EMPTY,
        adjacent_tokens: KindMask::EMPTY,
    };
    for (word_idx, &screen_mask) in base.token_screen_bits.iter().enumerate() {
        let Some(admit_word) = scratch.admitted_bits.get(word_idx) else {
            break;
        };
        let live = admit_word.0 & screen_mask;
        if live != 0 {
            screen_token_per_kind_word(tree, program, &tree_masks, word_idx, live, scratch);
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
    if program.body.base_admit.token_tree_screens.is_empty() {
        return token_masks;
    }
    if token_masks.availability == MaskAvailability::Supported {
        apply_token_tree_screens_bulk(scratch, program, token_masks.present, token_masks.adjacent);
    } else {
        apply_token_tree_screens_per_kind(tree, scratch, program);
    }
    token_masks
}
