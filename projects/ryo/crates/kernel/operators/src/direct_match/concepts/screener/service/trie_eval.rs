//! Private trie-liveness and dead-branch helpers used by `tables_effective_trie`.

use crate::direct_match::concepts::vm_ir::schema::{BitWord, TRIE_EMPTY, TrieId};
use crate::direct_match::concepts::vm_trie::schema::{KindLut, SplitKey, TextTrie};
use ryo_language::Flag;

/// Test whether a trie node identifier is the empty sentinel.
#[inline]
pub(super) const fn trie_is_empty(id: TrieId) -> Flag {
    if id.0 == TRIE_EMPTY.0 {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Test whether a trie node has any admitted clause reachable in `trie_live`.
#[inline]
pub(super) fn trie_is_live(trie_live: &[BitWord], id: TrieId) -> Flag {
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

/// Return `Flag::Raised` iff every non-wildcard branch of `trie` is dead in `trie_live`.
#[inline]
pub(super) fn text_trie_all_dead_live(trie_live: &[BitWord], trie: &TextTrie) -> Flag {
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
pub(super) fn kind_lut_all_dead_live(trie_live: &[BitWord], lut: &KindLut) -> Flag {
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
pub(super) fn split_branches_all_dead_live(trie_live: &[BitWord], key: &SplitKey) -> Flag {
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
