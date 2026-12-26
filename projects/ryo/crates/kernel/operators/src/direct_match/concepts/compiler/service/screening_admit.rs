//! Precomputed file-guard deduplication groups and base-admit bitsets + trie/kind deltas.

use super::super::constants::{CHUNK_SIZE, KF_ACTIVE, KF_CACHE_TOKS, WORD_MASK, WORD_SHIFT};
use super::super::types::AdmitTables;
use crate::direct_match::concepts::vm_ir::schema::{ClauseSet, TrieNode};
use crate::direct_match::schema::{
    AdmittedMask, BaseAdmitState, ClauseId, CompiledClause, DescendBits, FileGuardGroup,
    ScreenedClauseDelta, TokenRootPresence,
};
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::MatchExtent;
use std::mem;

fn set_contains_cid(set: &ClauseSet, cid: ClauseId) -> Flag {
    let w = u16::try_from(cid.0 >> u32::from(WORD_SHIFT)).unwrap_or(u16::MAX);
    let bit = 1_u64 << (cid.0 & usize::from(WORD_MASK));
    if set.mask0 != 0 && set.word0 == w && (set.mask0 & bit) != 0 {
        return Flag::Raised;
    }
    if set.extra.iter().any(|&(ew, em)| ew == w && (em & bit) != 0) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

fn trie_node_contains(node: &TrieNode, cid: ClauseId) -> Flag {
    match node {
        TrieNode::SingleLeaf { cid: leaf_cid, .. } => {
            if usize::from(*leaf_cid) == cid.0 {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        TrieNode::Leaf(set)
        | TrieNode::ResetToRoot { live: set, .. }
        | TrieNode::Split { live: set, .. }
        | TrieNode::Field { live: set, .. }
        | TrieNode::ChildKind { live: set, .. } => set_contains_cid(set, cid),
    }
}

fn clause_set_intersects(set: &ClauseSet, admitted: AdmittedMask<'_>) -> Flag {
    if set.mask0 == 0 {
        return Flag::Lowered;
    }
    if admitted
        .0
        .get(usize::from(set.word0))
        .is_some_and(|&a| (a & set.mask0) != 0)
    {
        return Flag::Raised;
    }
    if set.extra.is_empty() {
        return Flag::Lowered;
    }
    if set.extra.iter().any(|&(w, mask)| {
        admitted
            .0
            .get(usize::from(w))
            .is_some_and(|&a| (a & mask) != 0)
    }) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

fn clause_set_count_live(set: &ClauseSet, admitted: AdmittedMask<'_>) -> Count {
    if set.mask0 == 0 {
        return Count(0);
    }
    let mut total = admitted
        .0
        .get(usize::from(set.word0))
        .map_or(0_usize, |&a| {
            usize::try_from((a & set.mask0).count_ones()).unwrap_or(0)
        });
    for &(w, mask) in &set.extra {
        if let Some(&a) = admitted.0.get(usize::from(w)) {
            total += usize::try_from((a & mask).count_ones()).unwrap_or(0);
        }
    }
    Count(total)
}

fn trie_node_intersects(node: &TrieNode, bits: AdmittedMask<'_>) -> Flag {
    match node {
        TrieNode::SingleLeaf { word, bit, .. } => {
            if bits
                .0
                .get(usize::from(*word))
                .is_some_and(|&a| (a & *bit) != 0)
            {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        TrieNode::Leaf(set)
        | TrieNode::ResetToRoot { live: set, .. }
        | TrieNode::Split { live: set, .. }
        | TrieNode::Field { live: set, .. }
        | TrieNode::ChildKind { live: set, .. } => clause_set_intersects(set, bits),
    }
}

pub(super) fn build_admit_tables(
    clauses: &[CompiledClause],
    arena: &[TrieNode],
    emit_by_kind: &[Vec<ClauseId>],
    exclude_by_kind: &[Vec<ClauseId>],
    kind_clause_sets: &[ClauseSet],
    kind_token_sets: &[ClauseSet],
    kind_reuse_tok_sets: &[ClauseSet],
) -> AdmitTables {
    let kind_count = emit_by_kind.len();
    let mut base_admitted_bits = vec![0_u64; clauses.len().div_ceil(CHUNK_SIZE)];
    let mut base_descend = DescendBits::default();
    let descend_words = base_descend.0.len();
    let mut base_descend_unknown = Flag::Lowered;
    let mut base_has_token_roots = Flag::Lowered;
    let mut base_needs_tokens = Flag::Lowered;
    let mut base_needs_cfg = Flag::Lowered;
    let mut base_needs_ancestors = Flag::Lowered;
    let mut any_unscreened = Flag::Lowered;
    let mut screened_clauses = Vec::new();
    let mut file_guard_groups: Vec<FileGuardGroup> = Vec::new();
    for (idx, c) in clauses.iter().enumerate() {
        let cid = ClauseId(idx);
        if !c.file_guards.is_empty() || !c.file_or_groups.is_empty() {
            let same = file_guard_groups.iter_mut().find(|g| {
                let rep = &clauses[g.representative.0];
                rep.file_guards.len() == c.file_guards.len()
                    && rep.file_or_groups.len() == c.file_or_groups.len()
                    && rep
                        .file_guards
                        .iter()
                        .zip(&c.file_guards)
                        .all(|(a, b)| a.condition == b.condition)
                    && rep
                        .file_or_groups
                        .iter()
                        .zip(&c.file_or_groups)
                        .all(|(a, b)| {
                            a.0.len() == b.0.len()
                                && a.0.iter().zip(&b.0).all(|(x, y)| {
                                    x.len() == y.len()
                                        && x.iter()
                                            .zip(y.iter())
                                            .all(|(p, q)| p.condition == q.condition)
                                })
                        })
            });
            if let Some(group) = same {
                let mut members = group.members.to_vec();
                members.push(cid);
                group.members = members.into_boxed_slice();
            } else {
                file_guard_groups.push(FileGuardGroup {
                    representative: cid,
                    members: Box::new([cid]),
                });
            }
        }
        let is_exclude = matches!(
            c.extent,
            MatchExtent::Exclude(_) | MatchExtent::ExcludeSpan(_)
        );
        if !is_exclude
            && c.file_guards.is_empty()
            && c.file_or_groups.is_empty()
            && c.literal_groups.is_empty()
            && c.regex_ids.is_empty()
        {
            any_unscreened = Flag::Raised;
            base_admitted_bits[idx >> u32::from(WORD_SHIFT)] |=
                1_u64 << (idx & usize::from(WORD_MASK));
            for w in 0..descend_words {
                base_descend.0[w] |= c.descend_bits.0[w];
            }
            if c.descend_unknown == Flag::Raised {
                base_descend_unknown = Flag::Raised;
            }
            if matches!(c.token_root, TokenRootPresence::Token(_)) {
                base_has_token_roots = Flag::Raised;
            }
            if c.needs_tokens == Flag::Raised {
                base_needs_tokens = Flag::Raised;
            }
            if c.needs_cfg == Flag::Raised {
                base_needs_cfg = Flag::Raised;
            }
            if c.needs_ancestors == Flag::Raised {
                base_needs_ancestors = Flag::Raised;
            }
        } else {
            screened_clauses.push(cid);
        }
    }

    let base_trie_live: Box<[Flag]> = arena
        .iter()
        .map(|node| trie_node_intersects(node, AdmittedMask(&base_admitted_bits)))
        .collect();
    let mut base_kind_flags = Vec::with_capacity(kind_count);
    let mut base_kind_tok_counts = Vec::with_capacity(kind_count);
    for (kidx, cset) in kind_clause_sets.iter().enumerate() {
        let tok_count =
            clause_set_count_live(&kind_token_sets[kidx], AdmittedMask(&base_admitted_bits));
        base_kind_tok_counts.push(u16::try_from(tok_count.0).unwrap_or(u16::MAX));
        let mut kf = 0_u8;
        if clause_set_intersects(cset, AdmittedMask(&base_admitted_bits)) == Flag::Raised {
            kf |= KF_ACTIVE;
            if tok_count.0 >= 2
                || clause_set_intersects(
                    &kind_reuse_tok_sets[kidx],
                    AdmittedMask(&base_admitted_bits),
                ) == Flag::Raised
            {
                kf |= KF_CACHE_TOKS;
            }
        }
        base_kind_flags.push(kf);
    }

    let mut emit_clause_kinds: Vec<Vec<u16>> = vec![Vec::new(); clauses.len()];
    for (kidx, bucket) in emit_by_kind.iter().enumerate() {
        if let Ok(k16) = u16::try_from(kidx) {
            for &cid in bucket {
                emit_clause_kinds[cid.0].push(k16);
            }
        }
    }
    let mut exclude_clause_kinds: Vec<Vec<u16>> = vec![Vec::new(); clauses.len()];
    for (kidx, bucket) in exclude_by_kind.iter().enumerate() {
        if let Ok(k16) = u16::try_from(kidx) {
            for &cid in bucket {
                exclude_clause_kinds[cid.0].push(k16);
            }
        }
    }
    let mut screened_deltas = Vec::with_capacity(screened_clauses.len());
    let mut exclude_deltas = Vec::new();
    for &cid in &screened_clauses {
        let c = &clauses[cid.0];
        let is_exclude = matches!(
            c.extent,
            MatchExtent::Exclude(_) | MatchExtent::ExcludeSpan(_)
        );
        let mut trie_nodes = Vec::new();
        for (nid, node) in arena.iter().enumerate() {
            if (is_exclude || base_trie_live[nid] == Flag::Lowered)
                && trie_node_contains(node, cid) == Flag::Raised
                && let Ok(n32) = u32::try_from(nid)
            {
                trie_nodes.push(n32);
            }
        }
        if is_exclude {
            exclude_deltas.push(ScreenedClauseDelta {
                clause: cid,
                trie_nodes: trie_nodes.into_boxed_slice(),
                kinds: mem::take(&mut exclude_clause_kinds[cid.0]).into_boxed_slice(),
                root_needs_tokens: c.root_needs_tokens,
                reuses_root_tokens: c.reuses_root_tokens,
            });
        } else {
            screened_deltas.push(ScreenedClauseDelta {
                clause: cid,
                trie_nodes: trie_nodes.into_boxed_slice(),
                kinds: mem::take(&mut emit_clause_kinds[cid.0]).into_boxed_slice(),
                root_needs_tokens: c.root_needs_tokens,
                reuses_root_tokens: c.reuses_root_tokens,
            });
        }
    }

    let base_admit = BaseAdmitState {
        admitted_bits: base_admitted_bits.into_boxed_slice(),
        descend_bits: base_descend,
        descend_words,
        descend_unknown: base_descend_unknown,
        has_token_roots: base_has_token_roots,
        needs_tokens: base_needs_tokens,
        needs_cfg: base_needs_cfg,
        needs_ancestors: base_needs_ancestors,
        any_unscreened,
        trie_live: base_trie_live,
        kind_flags: base_kind_flags.into_boxed_slice(),
        kind_tok_counts: base_kind_tok_counts.into_boxed_slice(),
        screened_deltas: screened_deltas.into_boxed_slice(),
        exclude_deltas: exclude_deltas.into_boxed_slice(),
    };
    AdmitTables {
        file_guard_groups: file_guard_groups.into_boxed_slice(),
        screened_clauses: screened_clauses.into_boxed_slice(),
        base_admit,
    }
}
