//! Pure canonical trie-liveness, dead-branch, and lookup helpers shared by screener, walk-pass, and trie-dispatch.

use super::{ClauseSet, KindLut, SplitKey, TextTrie, TrieNode};
use crate::direct_match::concepts::vm_ir::schema::{ClauseFastGate, TRIE_EMPTY, TrieId};
use crate::direct_match::schema::{BitWord, SourceBytes};
use ryo_language::{Flag, KindBits};

/// Test whether an ASCII byte is present in a 128-bit ASCII bitset.
#[inline]
pub(crate) const fn ascii_mask_contains(mask: &[u64; 2], byte: u8) -> Flag {
    if byte >= 128 {
        return Flag::Lowered;
    }
    let word = if (byte >> 6_u8) == 0 {
        mask[0]
    } else {
        mask[1]
    };
    if (word & (1_u64 << (byte & 63_u8))) != 0 {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Report whether `gate` imposes zero fast-gate checks on a candidate leaf clause.
#[inline]
pub(crate) const fn gate_is_trivial(gate: ClauseFastGate) -> Flag {
    if gate.flags == 0 && gate.min_len == 0 && gate.needle_a == 0 {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Test whether a trie node identifier is the empty sentinel.
#[inline]
pub(crate) const fn trie_is_empty(id: TrieId) -> Flag {
    if id.0 == TRIE_EMPTY.0 {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Test whether a trie node has any admitted clause reachable in `trie_live`.
#[inline]
pub(crate) fn trie_is_live(trie_live: &[BitWord], id: TrieId) -> Flag {
    let Ok(idx) = usize::try_from(id.0) else {
        return Flag::Lowered;
    };
    let Some(word) = trie_live.get(idx >> 6_u32) else {
        return Flag::Lowered;
    };
    if (word.0 & (1_u64 << (idx & 63))) != 0 {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Return `id` when non-empty and live in `trie_live`, otherwise `TRIE_EMPTY`.
#[inline]
pub(crate) fn live_or_empty(trie_live: &[BitWord], id: TrieId) -> TrieId {
    if trie_is_empty(id) == Flag::Lowered && trie_is_live(trie_live, id) == Flag::Raised {
        id
    } else {
        TRIE_EMPTY
    }
}

/// Return `Flag::Raised` iff at least one clause in `set` is set in `admitted_bits`.
#[inline]
pub(crate) fn clause_set_is_live(admitted_bits: &[BitWord], set: &ClauseSet) -> Flag {
    if set.mask0 == 0 {
        return Flag::Lowered;
    }
    if admitted_bits
        .get(usize::from(set.word0))
        .is_some_and(|word| (word.0 & set.mask0) != 0)
    {
        return Flag::Raised;
    }
    for &(word_idx, mask) in &set.extra {
        if admitted_bits
            .get(usize::from(word_idx))
            .is_some_and(|word| (word.0 & mask) != 0)
        {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Return `Flag::Raised` iff every non-wildcard branch of `trie` is dead for this file.
#[inline]
pub(crate) fn text_trie_all_dead(
    admitted_bits: &[BitWord],
    trie_live: &[BitWord],
    trie: &TextTrie,
) -> Flag {
    let dead = match trie {
        TextTrie::Empty => true,
        TextTrie::One { id, .. } => trie_is_live(trie_live, *id) == Flag::Lowered,
        TextTrie::Small(detail) => detail
            .entries
            .iter()
            .all(|entry| trie_is_live(trie_live, entry.id) == Flag::Lowered),
        TextTrie::Hash(detail) => {
            clause_set_is_live(admitted_bits, &detail.branch_clauses) == Flag::Lowered
        }
    };
    if dead { Flag::Raised } else { Flag::Lowered }
}

/// Return `Flag::Raised` iff every non-wildcard branch of `lut` is dead for this file.
#[inline]
pub(crate) fn kind_lut_all_dead(
    admitted_bits: &[BitWord],
    trie_live: &[BitWord],
    lut: &KindLut,
) -> Flag {
    let dead = match lut {
        KindLut::Empty => true,
        KindLut::One(_, id0) => trie_is_live(trie_live, *id0) == Flag::Lowered,
        KindLut::Two(_, id0, _, id1) => {
            trie_is_live(trie_live, *id0) == Flag::Lowered
                && trie_is_live(trie_live, *id1) == Flag::Lowered
        }
        KindLut::Table(table) => {
            clause_set_is_live(admitted_bits, &table.branch_clauses) == Flag::Lowered
        }
    };
    if dead { Flag::Raised } else { Flag::Lowered }
}

/// Return `Flag::Raised` if every constrained branch of `key` is dead for this file.
#[inline]
pub(crate) fn split_branches_all_dead(
    admitted_bits: &[BitWord],
    trie_live: &[BitWord],
    key: &SplitKey,
) -> Flag {
    let dead = match key {
        SplitKey::FactZero { next, .. }
        | SplitKey::FactCmpSpan { next, .. }
        | SplitKey::HasSemanticEdge { next, .. }
        | SplitKey::HasByte { next, .. }
        | SplitKey::NotInText { next, .. }
        | SplitKey::NotInStaticName { next, .. }
        | SplitKey::NotInStringDecoded { next, .. } => {
            trie_is_live(trie_live, *next) == Flag::Lowered
        }
        SplitKey::FactRegex(split) => trie_is_live(trie_live, split.next) == Flag::Lowered,
        SplitKey::TextRegex(split) => trie_is_live(trie_live, split.next) == Flag::Lowered,
        SplitKey::ScopedGuards(split) => trie_is_live(trie_live, split.next) == Flag::Lowered,
        SplitKey::BindingState(table) => {
            let [b0, b1, b2, b3] = **table;
            trie_is_live(trie_live, b0) == Flag::Lowered
                && trie_is_live(trie_live, b1) == Flag::Lowered
                && trie_is_live(trie_live, b2) == Flag::Lowered
                && trie_is_live(trie_live, b3) == Flag::Lowered
        }
        SplitKey::BindingAccess(table) => {
            let [b0, b1, b2, b3, b4] = **table;
            trie_is_live(trie_live, b0) == Flag::Lowered
                && trie_is_live(trie_live, b1) == Flag::Lowered
                && trie_is_live(trie_live, b2) == Flag::Lowered
                && trie_is_live(trie_live, b3) == Flag::Lowered
                && trie_is_live(trie_live, b4) == Flag::Lowered
        }
        SplitKey::Text(trie)
        | SplitKey::StaticName(trie)
        | SplitKey::QualifiedName(trie)
        | SplitKey::BindingKind(trie)
        | SplitKey::BindingTargetText(trie)
        | SplitKey::BindingTarget(trie)
        | SplitKey::Op(trie) => text_trie_all_dead(admitted_bits, trie_live, trie) == Flag::Raised,
        SplitKey::Tag(lut) | SplitKey::ParentKind(lut) => {
            kind_lut_all_dead(admitted_bits, trie_live, lut) == Flag::Raised
        }
        SplitKey::FirstByte(fb) => {
            clause_set_is_live(admitted_bits, &fb.branch_clauses) == Flag::Lowered
        }
    };
    if dead { Flag::Raised } else { Flag::Lowered }
}

/// Look up a syntax kind in a compiled `KindLut`.
#[inline]
pub(crate) fn kind_lut_get(lut: &KindLut, kind: KindBits) -> TrieId {
    let raw = u16::from(kind);
    match lut {
        KindLut::Empty => TRIE_EMPTY,
        KindLut::One(k0, id0) => {
            if *k0 == raw {
                *id0
            } else {
                TRIE_EMPTY
            }
        }
        KindLut::Two(k0, id0, k1, id1) => {
            if *k0 == raw {
                *id0
            } else if *k1 == raw {
                *id1
            } else {
                TRIE_EMPTY
            }
        }
        KindLut::Table(table) => {
            let Some(&slot) = table.kind_to_slot.get(usize::from(raw)) else {
                return TRIE_EMPTY;
            };
            if slot == u16::MAX {
                return TRIE_EMPTY;
            }
            match table.slots.get(usize::from(slot)) {
                Some(&id) => id,
                None => TRIE_EMPTY,
            }
        }
    }
}

/// Return `Flag::Raised` iff every non-wildcard branch of `trie` is dead in `trie_live`.
#[inline]
pub(crate) fn text_trie_all_dead_live(trie_live: &[BitWord], trie: &TextTrie) -> Flag {
    let dead = match trie {
        TextTrie::Empty => true,
        TextTrie::One { id, .. } => trie_is_live(trie_live, *id) == Flag::Lowered,
        TextTrie::Small(detail) => detail
            .entries
            .iter()
            .all(|entry| trie_is_live(trie_live, entry.id) == Flag::Lowered),
        TextTrie::Hash(detail) => detail
            .map
            .values()
            .all(|&id| trie_is_live(trie_live, id) == Flag::Lowered),
    };
    if dead { Flag::Raised } else { Flag::Lowered }
}

/// Return `Flag::Raised` iff every non-wildcard branch of `lut` is dead in `trie_live`.
#[inline]
pub(crate) fn kind_lut_all_dead_live(trie_live: &[BitWord], lut: &KindLut) -> Flag {
    let dead = match lut {
        KindLut::Empty => true,
        KindLut::One(_, id0) => trie_is_live(trie_live, *id0) == Flag::Lowered,
        KindLut::Two(_, id0, _, id1) => {
            trie_is_live(trie_live, *id0) == Flag::Lowered
                && trie_is_live(trie_live, *id1) == Flag::Lowered
        }
        KindLut::Table(table) => table
            .slots
            .iter()
            .all(|&id| trie_is_live(trie_live, id) == Flag::Lowered),
    };
    if dead { Flag::Raised } else { Flag::Lowered }
}

/// Return `Flag::Raised` iff every constrained branch of `key` is dead in `trie_live`.
#[inline]
pub(crate) fn split_branches_all_dead_live(trie_live: &[BitWord], key: &SplitKey) -> Flag {
    let dead = match key {
        SplitKey::FactZero { next, .. }
        | SplitKey::FactCmpSpan { next, .. }
        | SplitKey::HasSemanticEdge { next, .. }
        | SplitKey::HasByte { next, .. }
        | SplitKey::NotInText { next, .. }
        | SplitKey::NotInStaticName { next, .. }
        | SplitKey::NotInStringDecoded { next, .. } => {
            trie_is_live(trie_live, *next) == Flag::Lowered
        }
        SplitKey::FactRegex(split) => trie_is_live(trie_live, split.next) == Flag::Lowered,
        SplitKey::TextRegex(split) => trie_is_live(trie_live, split.next) == Flag::Lowered,
        SplitKey::ScopedGuards(split) => trie_is_live(trie_live, split.next) == Flag::Lowered,
        SplitKey::BindingState(table) => {
            let [b0, b1, b2, b3] = **table;
            trie_is_live(trie_live, b0) == Flag::Lowered
                && trie_is_live(trie_live, b1) == Flag::Lowered
                && trie_is_live(trie_live, b2) == Flag::Lowered
                && trie_is_live(trie_live, b3) == Flag::Lowered
        }
        SplitKey::BindingAccess(table) => {
            let [b0, b1, b2, b3, b4] = **table;
            trie_is_live(trie_live, b0) == Flag::Lowered
                && trie_is_live(trie_live, b1) == Flag::Lowered
                && trie_is_live(trie_live, b2) == Flag::Lowered
                && trie_is_live(trie_live, b3) == Flag::Lowered
                && trie_is_live(trie_live, b4) == Flag::Lowered
        }
        SplitKey::Text(trie)
        | SplitKey::StaticName(trie)
        | SplitKey::QualifiedName(trie)
        | SplitKey::BindingKind(trie)
        | SplitKey::BindingTargetText(trie)
        | SplitKey::BindingTarget(trie)
        | SplitKey::Op(trie) => text_trie_all_dead_live(trie_live, trie) == Flag::Raised,
        SplitKey::Tag(lut) | SplitKey::ParentKind(lut) => {
            kind_lut_all_dead_live(trie_live, lut) == Flag::Raised
        }
        SplitKey::FirstByte(fb) => {
            trie_is_live(trie_live, fb.non_ascii) == Flag::Lowered
                && fb
                    .buckets
                    .iter()
                    .all(|&id| trie_is_live(trie_live, id) == Flag::Lowered)
        }
    };
    if dead { Flag::Raised } else { Flag::Lowered }
}

/// Look up an exact byte slice inside a compiled `TextTrie`.
#[inline]
pub(crate) fn text_trie_get(trie: &TextTrie, key: SourceBytes<'_>) -> TrieId {
    match trie {
        TextTrie::Empty => TRIE_EMPTY,
        TextTrie::One {
            first_byte,
            len,
            id,
            word,
        } => {
            if key.0.len() == usize::from(*len)
                && key.0.first().is_none_or(|&byte| byte == *first_byte)
                && word.as_ref() == key.0
            {
                *id
            } else {
                TRIE_EMPTY
            }
        }
        TextTrie::Small(detail) => {
            let len = key.0.len();
            if len >= 64 || (detail.len_mask & (1_u64 << len)) == 0 {
                return TRIE_EMPTY;
            }
            let first = key.0.first().copied().unwrap_or(0);
            if first < 128 && ascii_mask_contains(&detail.first_byte, first) == Flag::Lowered {
                return TRIE_EMPTY;
            }
            for entry in &detail.entries {
                if usize::from(entry.len) == len
                    && (len == 0 || entry.first_byte == first)
                    && entry.word.as_ref() == key.0
                {
                    return entry.id;
                }
            }
            TRIE_EMPTY
        }
        TextTrie::Hash(detail) => {
            let len = key.0.len();
            if len < detail.min_len || len > detail.max_len {
                return TRIE_EMPTY;
            }
            if len < 64 && (detail.len_mask & (1_u64 << len)) == 0 {
                return TRIE_EMPTY;
            }
            if let Some(&first) = key.0.first()
                && first < 128
                && ascii_mask_contains(&detail.first_byte, first) == Flag::Lowered
            {
                return TRIE_EMPTY;
            }
            if let Some(&last) = key.0.last()
                && last < 128
                && ascii_mask_contains(&detail.last_byte, last) == Flag::Lowered
            {
                return TRIE_EMPTY;
            }
            match detail.map.get(key.0) {
                Some(&id) => id,
                None => TRIE_EMPTY,
            }
        }
    }
}

/// Report whether `id` points to a terminal leaf node (`SingleLeaf`, `DirectLeaf`, `ResumeLeaf`, or `Leaf`).
#[inline]
pub(crate) fn is_terminal_leaf(arena: &[TrieNode], id: TrieId) -> Flag {
    let leaf = usize::try_from(id.0)
        .ok()
        .and_then(|idx| arena.get(idx))
        .is_some_and(|node| {
            matches!(
                node,
                TrieNode::SingleLeaf { .. }
                    | TrieNode::DirectLeaf(_)
                    | TrieNode::ResumeLeaf(_)
                    | TrieNode::Leaf(_)
            )
        });
    if leaf { Flag::Raised } else { Flag::Lowered }
}
