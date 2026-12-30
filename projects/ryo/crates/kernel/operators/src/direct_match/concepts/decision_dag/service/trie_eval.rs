//! Pure canonical trie-liveness, dead-branch, lookup, and inline local-predicate helpers for `decision_dag`.

use super::super::types::{DagAsciiBitmap, DagAsciiByte, LeafClauseOrdinal, LeafOverrideTable};
use crate::direct_match::concepts::vm_ir::schema::{
    BitWord, ClauseFastGate, CompiledFactConst, CompiledFactTest, CompiledRegex, KindFilter,
    SourceBytes, TRIE_EMPTY, TrieId,
};
use crate::direct_match::concepts::vm_trie::schema::{
    ClauseSet, KindLut, LeafOverride, LeafOverrideLookup, MultiLeafData, SplitKey, TextTrie,
    TrieNode,
};
use memchr::memmem;
use ryo_language::connection::errors::WalkError;
use ryo_language::{Flag, KindBits};
use ryo_plan::pattern_plan::types::Comparison;
use std::cmp::Ordering;
use std::str;

/// Test whether an ASCII byte is present in a 128-bit ASCII bitset.
#[inline]
pub(super) const fn ascii_mask_contains(mask: DagAsciiBitmap<'_>, byte: DagAsciiByte) -> Flag {
    if byte.0 >= 128 {
        return Flag::Lowered;
    }
    let word = if (byte.0 >> 6_u8) == 0 {
        mask.0[0]
    } else {
        mask.0[1]
    };
    if (word & (1_u64 << (byte.0 & 63_u8))) != 0 {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Report whether `gate` imposes zero fast-gate checks on a candidate leaf clause.
#[inline]
pub(super) const fn gate_is_trivial(gate: ClauseFastGate) -> Flag {
    if gate.flags == 0 && gate.min_len == 0 && gate.needle_a == 0 {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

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

/// Return `id` when non-empty and live in `trie_live`, otherwise `TRIE_EMPTY`.
#[inline]
pub(super) fn live_or_empty(trie_live: &[BitWord], id: TrieId) -> TrieId {
    if trie_is_empty(id) == Flag::Lowered && trie_is_live(trie_live, id) == Flag::Raised {
        id
    } else {
        TRIE_EMPTY
    }
}

/// Return `Flag::Raised` iff at least one clause in `set` is set in `admitted_bits`.
#[inline]
pub(super) fn clause_set_is_live(admitted_bits: &[BitWord], set: &ClauseSet) -> Flag {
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
pub(super) fn text_trie_all_dead(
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
pub(super) fn kind_lut_all_dead(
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
pub(super) fn split_branches_all_dead(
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
pub(super) fn kind_lut_get(lut: &KindLut, kind: KindBits) -> TrieId {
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

/// Look up an exact byte slice inside a compiled `TextTrie`.
#[inline]
pub(super) fn text_trie_get(trie: &TextTrie, key: SourceBytes<'_>) -> TrieId {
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
            if first < 128
                && ascii_mask_contains(DagAsciiBitmap(&detail.first_byte), DagAsciiByte(first))
                    == Flag::Lowered
            {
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
                && ascii_mask_contains(DagAsciiBitmap(&detail.first_byte), DagAsciiByte(first))
                    == Flag::Lowered
            {
                return TRIE_EMPTY;
            }
            if let Some(&last) = key.0.last()
                && last < 128
                && ascii_mask_contains(DagAsciiBitmap(&detail.last_byte), DagAsciiByte(last))
                    == Flag::Lowered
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
pub(super) fn is_terminal_leaf(arena: &[TrieNode], id: TrieId) -> Flag {
    let Ok(idx) = usize::try_from(id.0) else {
        return Flag::Lowered;
    };
    let leaf = arena.get(idx).is_some_and(|node| {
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

/// Look up an optional per-clause direct/resume override via binary search on `cid`.
#[inline]
pub(super) fn lookup_leaf_override(
    leaf: &MultiLeafData,
    table: LeafOverrideTable<'_>,
    cid: LeafClauseOrdinal,
) -> Result<LeafOverrideLookup, WalkError> {
    if leaf.overrides_len == 0 {
        return Ok(LeafOverrideLookup::Matcher);
    }
    let Ok(lo) = usize::try_from(leaf.overrides_start) else {
        return Err(WalkError::Library);
    };
    let Some(hi) = lo.checked_add(usize::from(leaf.overrides_len)) else {
        return Err(WalkError::Library);
    };
    let Some(slice) = table.0.get(lo..hi) else {
        return Err(WalkError::Library);
    };
    match slice.binary_search_by_key(&cid.0, |&(id, _)| id) {
        Ok(idx) => match slice.get(idx) {
            Some(&(_, LeafOverride::Direct(plan_id))) => Ok(LeafOverrideLookup::Direct(plan_id)),
            Some(&(_, LeafOverride::Resume(spec_id))) => Ok(LeafOverrideLookup::Resume(spec_id)),
            None => Err(WalkError::Library),
        },
        Err(_) => Ok(LeafOverrideLookup::Matcher),
    }
}

/// Test whether `kind` satisfies a general compiled `KindFilter`.
#[inline]
pub(super) fn kind_filter_matches(filter: &KindFilter, kind: KindBits) -> Flag {
    let matched = match filter {
        KindFilter::Any => true,
        KindFilter::One(first) => kind == *first,
        KindFilter::Two(first, second) => kind == *first || kind == *second,
        KindFilter::Mask(mask) => mask[kind] == Flag::Raised,
    };
    if matched { Flag::Raised } else { Flag::Lowered }
}

/// Test whether compiled fast-path or full regex `regex` matches `hay`.
#[inline]
pub(super) fn regex_is_match(regex: &CompiledRegex, hay: SourceBytes<'_>) -> Flag {
    let matched = match regex {
        CompiledRegex::StartsWith(prefix) => hay.0.starts_with(prefix),
        CompiledRegex::EndsWith(suffix) => hay.0.ends_with(suffix),
        CompiledRegex::ExactOneOf(set) => set.iter().any(|word| word.as_ref() == hay.0),
        CompiledRegex::SingleByteClass(mask) => {
            matches!(hay.0, [byte] if ascii_mask_contains(DagAsciiBitmap(mask), DagAsciiByte(*byte)) == Flag::Raised)
        }
        CompiledRegex::PrefixAsciiClass(data) => hay
            .0
            .strip_prefix(data.prefix.as_ref())
            .is_some_and(|rest| {
                rest.len() >= usize::from(data.min_rep)
                    && rest.iter().all(|&byte| {
                        ascii_mask_contains(DagAsciiBitmap(&data.class), DagAsciiByte(byte))
                            == Flag::Raised
                    })
            }),
        CompiledRegex::AnyAsciiOrWords(data) => {
            hay.0.iter().any(|&byte| {
                ascii_mask_contains(DagAsciiBitmap(&data.mask), DagAsciiByte(byte)) == Flag::Raised
            }) || data
                .words
                .iter()
                .any(|word| memmem::find(hay.0, word).is_some())
        }
        CompiledRegex::StartsWithOneOf(data) => {
            if hay.0.len() < data.min_len {
                false
            } else if data.has_first_byte == Flag::Raised
                && let Some(&byte) = hay.0.first()
                && ascii_mask_contains(DagAsciiBitmap(&data.first_byte), DagAsciiByte(byte))
                    == Flag::Lowered
            {
                false
            } else {
                data.prefixes.iter().any(|prefix| hay.0.starts_with(prefix))
            }
        }
        CompiledRegex::Full(data) => {
            if hay.0.len() < data.min_len {
                false
            } else if data.has_first_byte == Flag::Raised
                && let Some(&byte) = hay.0.first()
                && ascii_mask_contains(DagAsciiBitmap(&data.first_byte), DagAsciiByte(byte))
                    == Flag::Lowered
            {
                false
            } else {
                data.regex.0.is_match(hay.0)
            }
        }
    };
    if matched { Flag::Raised } else { Flag::Lowered }
}

/// Map an ordering comparison outcome according to relational `op`.
#[inline]
const fn apply_ord(op: Comparison, ord: Ordering) -> Flag {
    let matched = match op {
        Comparison::Equal => matches!(ord, Ordering::Equal),
        Comparison::Unequal => !matches!(ord, Ordering::Equal),
        Comparison::Less => matches!(ord, Ordering::Less),
        Comparison::Greater => matches!(ord, Ordering::Greater),
        Comparison::AtMost => !matches!(ord, Ordering::Greater),
        Comparison::AtLeast => !matches!(ord, Ordering::Less),
        Comparison::Matches
        | Comparison::Excludes
        | Comparison::In
        | Comparison::NotIn
        | Comparison::StartsWith
        | Comparison::NotStartsWith
        | Comparison::EndsWith
        | Comparison::NotEndsWith
        | Comparison::Glob
        | Comparison::NotGlob => false,
    };
    if matched { Flag::Raised } else { Flag::Lowered }
}

/// Compare UTF-8 `actual` bytes case-insensitively against pre-lowercased bytes without allocating.
fn utf8_eq_lower_bytes(actual: SourceBytes<'_>, expected_lower: SourceBytes<'_>) -> Flag {
    let Ok(text) = str::from_utf8(actual.0) else {
        return Flag::Lowered;
    };
    let mut rest = expected_lower.0;
    let mut utf8_buf = [0_u8; 4];
    for lc in text.chars().flat_map(char::to_lowercase) {
        let encoded = lc.encode_utf8(&mut utf8_buf).as_bytes();
        let Some(tail) = rest.strip_prefix(encoded) else {
            return Flag::Lowered;
        };
        rest = tail;
    }
    if rest.is_empty() {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Compare `actual` case-insensitively against a pre-lowercased ASCII byte slice.
#[inline]
fn bytes_eq_ascii_lower(actual: SourceBytes<'_>, expected_lower_ascii: SourceBytes<'_>) -> Flag {
    if actual.0.is_ascii() {
        if actual.0.eq_ignore_ascii_case(expected_lower_ascii.0) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    } else {
        utf8_eq_lower_bytes(actual, expected_lower_ascii)
    }
}

/// Evaluate a compiled fact predicate directly against raw borrowed UTF-8 bytes.
#[inline]
pub(super) fn check_fact_test_bytes(actual: SourceBytes<'_>, test: &CompiledFactTest) -> Flag {
    let matched = match &test.expected {
        CompiledFactConst::Number(_) => return Flag::Lowered,
        CompiledFactConst::Bytes(expected) => {
            return apply_ord(test.operator, actual.0.cmp(expected.as_ref()));
        }
        CompiledFactConst::ByteSet(set) => {
            set.iter().any(|entry| entry.as_ref() == actual.0) == (test.operator == Comparison::In)
        }
        CompiledFactConst::BytesCi(expected) => {
            (bytes_eq_ascii_lower(actual, SourceBytes(expected.as_ref())) == Flag::Raised)
                == (test.operator == Comparison::Equal)
        }
        CompiledFactConst::ByteSetCi(set) => {
            if actual.0.is_ascii() {
                set.iter()
                    .any(|entry| actual.0.eq_ignore_ascii_case(entry.as_ref()))
                    == (test.operator == Comparison::In)
            } else {
                let hit = set.iter().any(|entry| {
                    utf8_eq_lower_bytes(actual, SourceBytes(entry.as_ref())) == Flag::Raised
                });
                hit == (test.operator == Comparison::In)
            }
        }
        CompiledFactConst::Regex(regex) => {
            (regex_is_match(regex, actual) == Flag::Raised)
                == (test.operator == Comparison::Matches)
        }
    };
    if matched { Flag::Raised } else { Flag::Lowered }
}
