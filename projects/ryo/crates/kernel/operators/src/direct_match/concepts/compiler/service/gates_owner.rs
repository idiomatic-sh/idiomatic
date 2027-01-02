//! Grammar-closure pruning of AST owner-kind masks for AST-owned token-root clauses.

use super::classify;
use crate::direct_match::concepts::compiler::types::DraftClause;
use crate::direct_match::concepts::compiler_screening::types::GrammarReachIndex;
use crate::direct_match::concepts::program_ir::schema::{TokenRootMeta, TokenRootPresence};
use crate::direct_match::concepts::vm_ir::schema::DescendBits;
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{Flag, KindBits};
use ryo_plan::pattern_plan::types::{EdgePath, Navigation};

/// Computes the union of grammar root bitsets from `map` across `target_kinds`, returning
/// `[u64::MAX; 16]` (open-world unbounded) if any target kind is never declared in `map`.
fn union_open_world_bits(
    map: &FxHashMap<KindBits, DescendBits>,
    target_kinds: &[KindBits],
) -> DescendBits {
    let mut reach = [0_u64; 16];
    for &kind in target_kinds {
        let Some(roots) = map.get(&kind) else {
            return DescendBits([u64::MAX; 16]);
        };
        let w = &roots.0;
        reach[0] |= w[0];
        reach[1] |= w[1];
        reach[2] |= w[2];
        reach[3] |= w[3];
        reach[4] |= w[4];
        reach[5] |= w[5];
        reach[6] |= w[6];
        reach[7] |= w[7];
        reach[8] |= w[8];
        reach[9] |= w[9];
        reach[10] |= w[10];
        reach[11] |= w[11];
        reach[12] |= w[12];
        reach[13] |= w[13];
        reach[14] |= w[14];
        reach[15] |= w[15];
    }
    DescendBits(reach)
}

/// Intersects `keep` with open-world-permitted roots (`(!defined_roots) | allowed`).
fn intersect_open_world(
    keep: DescendBits,
    defined: DescendBits,
    allowed: DescendBits,
) -> DescendBits {
    let mut out = keep.0;
    for ((dst, &def), &allow) in out.iter_mut().zip(&defined.0).zip(&allowed.0) {
        *dst &= (!def) | allow;
    }
    DescendBits(out)
}

/// Computes the open-world `DescendBits` mask of grammar-permitted AST owner kinds for `draft`.
pub(super) fn compute_token_root_owner_keep(
    index: &GrammarReachIndex,
    draft: &DraftClause,
) -> DescendBits {
    let mut keep = DescendBits([u64::MAX; 16]);
    if index.has_grammar == Flag::Lowered {
        return keep;
    }
    let TokenRootPresence::Token(meta) = &draft.clause.token_root else {
        return keep;
    };
    if meta.flat_scope == Flag::Raised {
        return keep;
    }
    if !meta.kinds.is_empty() {
        let allowed = union_open_world_bits(&index.can_have_child, &meta.kinds);
        keep = intersect_open_world(keep, index.defined_roots, allowed);
    }
    let mut edge_idx = 0_usize;
    let mut sub_idx = 0_usize;
    while let Some(edge) = draft.root.edges.get(edge_idx) {
        if classify::pos_seal(edge.seal) != Flag::Raised
            || !matches!(edge.through, EdgePath::Direct)
            || edge.navigation != Navigation::Parent
        {
            edge_idx += 1;
            sub_idx = 0;
            continue;
        }
        let Some(sub) = edge.target.edges.get(sub_idx) else {
            edge_idx += 1;
            sub_idx = 0;
            continue;
        };
        sub_idx += 1;
        if classify::pos_seal(sub.seal) != Flag::Raised
            || !matches!(sub.through, EdgePath::Direct)
            || sub.target.kinds.is_empty()
        {
            continue;
        }
        if matches!(sub.navigation, Navigation::Child | Navigation::Field(_)) {
            let allowed = union_open_world_bits(&index.can_have_child, &sub.target.kinds);
            keep = intersect_open_world(keep, index.defined_roots, allowed);
        } else if sub.navigation == Navigation::Descendant {
            let allowed = union_open_world_bits(&index.can_reach, &sub.target.kinds);
            keep = intersect_open_world(keep, index.defined_roots, allowed);
        } else {
            // Other parent sub-edges do not constrain direct child/descendant productions.
        }
    }
    keep
}

/// Filters `meta.owner_kinds` against `keep` (or materializes it when `meta.has_owner_kinds` is lowered).
pub(super) fn pruned_owner_mask(meta: &TokenRootMeta, keep: DescendBits) -> KindMask {
    let mut pruned = KindMask::EMPTY;
    for raw in 0_u16..1024_u16 {
        let kind = KindBits(raw);
        let in_prev =
            meta.has_owner_kinds == Flag::Lowered || meta.owner_kinds[kind] == Flag::Raised;
        if in_prev
            && let Some(&word) = keep.0.get(usize::from(raw >> 6_u16))
            && (word & (1_u64 << (raw & 63_u16))) != 0
        {
            pruned.extend([kind]);
        }
    }
    pruned
}
