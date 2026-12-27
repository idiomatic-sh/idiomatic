//! Trie lookup and split-key dispatch helpers for `TrieDispatchService`.

use crate::direct_match::concepts::screener::types::ActiveScreenView;
use crate::direct_match::concepts::trie_dispatch::interface::TrieDispatchInput;
use crate::direct_match::concepts::vm_ir::schema::{TRIE_EMPTY, TrieId};
use crate::direct_match::concepts::vm_ir::trie::{
    ClauseSet, KindLut, SpanBound, SplitKey, TextTrie,
};
use crate::direct_match::schema::{BitWord, SourceBytes};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{SyntaxItemKey, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeFacts, NodeOperator, OperatorTag};
use ryo_language::{ByteSpan, Flag, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::Comparison;

/// Maximum span length scanned inline for `SplitKey::HasByte`.
const MAX_TRIE_BYTE_SCAN: usize = 4096;

/// Test whether an ASCII byte is present in a 128-bit ASCII bitset.
#[inline]
pub(super) const fn ascii_mask_contains(mask: &[u64; 2], byte: u8) -> Flag {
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

/// Slice a byte span out of `src`, returning `WalkError::Library` if out of bounds.
#[inline]
pub(super) fn slice_span(
    src: SourceBytes<'_>,
    span: ByteSpan,
) -> Result<SourceBytes<'_>, WalkError> {
    let Ok(lo) = usize::try_from(span.start.0) else {
        return Err(WalkError::Library);
    };
    let Ok(hi) = usize::try_from(span.end.0) else {
        return Err(WalkError::Library);
    };
    src.0.get(lo..hi).map(SourceBytes).ok_or(WalkError::Library)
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
pub(super) fn text_trie_all_dead(active: ActiveScreenView<'_>, trie: &TextTrie) -> Flag {
    let dead = match trie {
        TextTrie::Empty => true,
        TextTrie::One { id, .. } => trie_is_live(active.trie_live, *id) == Flag::Lowered,
        TextTrie::Small(detail) => detail
            .entries
            .iter()
            .all(|entry| trie_is_live(active.trie_live, entry.id) == Flag::Lowered),
        TextTrie::Hash(detail) => {
            clause_set_is_live(active.admitted_bits, &detail.branch_clauses) == Flag::Lowered
        }
    };
    if dead { Flag::Raised } else { Flag::Lowered }
}

/// Return `Flag::Raised` iff every non-wildcard branch of `lut` is dead for this file.
#[inline]
pub(super) fn kind_lut_all_dead(active: ActiveScreenView<'_>, lut: &KindLut) -> Flag {
    let dead = match lut {
        KindLut::Empty => true,
        KindLut::One(_, id0) => trie_is_live(active.trie_live, *id0) == Flag::Lowered,
        KindLut::Two(_, id0, _, id1) => {
            trie_is_live(active.trie_live, *id0) == Flag::Lowered
                && trie_is_live(active.trie_live, *id1) == Flag::Lowered
        }
        KindLut::Table(table) => {
            clause_set_is_live(active.admitted_bits, &table.branch_clauses) == Flag::Lowered
        }
    };
    if dead { Flag::Raised } else { Flag::Lowered }
}

/// Return `Flag::Raised` if every constrained branch of `key` is dead for this file,
/// allowing the cursor to skip `tree.fact()` / `with_fact_bytes()` / `has_semantic_edge()` / byte scanning completely.
#[inline]
pub(super) fn split_branches_all_dead(active: ActiveScreenView<'_>, key: &SplitKey) -> Flag {
    let trie_live = active.trie_live;
    let dead = match key {
        SplitKey::FactZero { next, .. }
        | SplitKey::FactCmpSpan { next, .. }
        | SplitKey::HasSemanticEdge { next, .. }
        | SplitKey::HasByte { next, .. } => trie_is_live(trie_live, *next) == Flag::Lowered,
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
        | SplitKey::Op(trie) => text_trie_all_dead(active, trie) == Flag::Raised,
        SplitKey::Tag(lut) | SplitKey::ParentKind(lut) => {
            kind_lut_all_dead(active, lut) == Flag::Raised
        }
        SplitKey::FirstByte(fb) => {
            clause_set_is_live(active.admitted_bits, &fb.branch_clauses) == Flag::Lowered
        }
    };
    if dead { Flag::Raised } else { Flag::Lowered }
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

/// Evaluate binding-fact `SplitKey` variants (`BindingState`, `BindingAccess`, `BindingTarget`).
#[inline]
fn lookup_split_binding<T>(tree: &T, key: &SplitKey, cur: T::Node) -> Result<TrieId, WalkError>
where
    T: SyntaxTreeServicePort,
{
    Ok(match key {
        SplitKey::BindingState(table) => match tree.fact(cur, SyntaxProperty::BindingState)? {
            SyntaxValue::BindingState(state) => match table.get(state.dense_index()) {
                Some(&id) => id,
                None => TRIE_EMPTY,
            },
            SyntaxValue::Absent
            | SyntaxValue::Number(_)
            | SyntaxValue::Text(_)
            | SyntaxValue::PatternStatus(_)
            | SyntaxValue::BindingAccess(_)
            | SyntaxValue::Expression(_)
            | SyntaxValue::FloatOrder { .. }
            | SyntaxValue::Items(_) => TRIE_EMPTY,
        },
        SplitKey::BindingAccess(table) => match tree.fact(cur, SyntaxProperty::BindingAccess)? {
            SyntaxValue::BindingAccess(access) => match table.get(access.dense_index()) {
                Some(&id) => id,
                None => TRIE_EMPTY,
            },
            SyntaxValue::Absent
            | SyntaxValue::Number(_)
            | SyntaxValue::Text(_)
            | SyntaxValue::PatternStatus(_)
            | SyntaxValue::BindingState(_)
            | SyntaxValue::Expression(_)
            | SyntaxValue::FloatOrder { .. }
            | SyntaxValue::Items(_) => TRIE_EMPTY,
        },
        SplitKey::BindingTarget(branches) => {
            match tree.fact(cur, SyntaxProperty::BindingTarget)? {
                SyntaxValue::Text(target) => {
                    text_trie_get(branches, SourceBytes(target.as_bytes()))
                }
                SyntaxValue::Items(items) => {
                    let mut hit = TRIE_EMPTY;
                    for item in items {
                        if let SyntaxItemKey::Text(target) = &item.key {
                            let id = text_trie_get(branches, SourceBytes(target.as_bytes()));
                            if trie_is_empty(id) == Flag::Lowered {
                                hit = id;
                                break;
                            }
                        }
                    }
                    hit
                }
                SyntaxValue::Absent
                | SyntaxValue::Number(_)
                | SyntaxValue::PatternStatus(_)
                | SyntaxValue::BindingState(_)
                | SyntaxValue::BindingAccess(_)
                | SyntaxValue::Expression(_)
                | SyntaxValue::FloatOrder { .. } => TRIE_EMPTY,
            }
        }
        SplitKey::Tag(_)
        | SplitKey::Text(_)
        | SplitKey::StaticName(_)
        | SplitKey::QualifiedName(_)
        | SplitKey::BindingKind(_)
        | SplitKey::BindingTargetText(_)
        | SplitKey::Op(_)
        | SplitKey::ParentKind(_)
        | SplitKey::FirstByte(_)
        | SplitKey::HasByte { .. }
        | SplitKey::FactZero { .. }
        | SplitKey::FactCmpSpan { .. }
        | SplitKey::HasSemanticEdge { .. } => TRIE_EMPTY,
    })
}

/// Evaluate numeric and first-byte `SplitKey` variants (`FirstByte`, `FactZero`, `FactCmpSpan`).
#[inline]
fn lookup_split_numeric<T>(
    tree: &T,
    input: &TrieDispatchInput<'_, T::Node>,
    key: &SplitKey,
    cur: T::Node,
    cur_facts: NodeFacts,
) -> Result<TrieId, WalkError>
where
    T: SyntaxTreeServicePort,
{
    Ok(match key {
        SplitKey::FirstByte(first_byte) => {
            let first = if cur_facts.span == input.root_facts.span {
                input.nbytes.0.first().copied()
            } else {
                slice_span(input.source, cur_facts.span)?.0.first().copied()
            };
            match first {
                Some(byte) if byte < 128 => match first_byte.lut.get(usize::from(byte)) {
                    Some(&idx) if idx != u8::MAX => {
                        match first_byte.buckets.get(usize::from(idx)) {
                            Some(&id) => id,
                            None => TRIE_EMPTY,
                        }
                    }
                    Some(_) | None => TRIE_EMPTY,
                },
                Some(_) | None => first_byte.non_ascii,
            }
        }
        SplitKey::FactZero { property, next } => match tree.fact(cur, *property)? {
            SyntaxValue::Number(num) if i64::from(num) == 0 => *next,
            SyntaxValue::Number(_)
            | SyntaxValue::Absent
            | SyntaxValue::Text(_)
            | SyntaxValue::PatternStatus(_)
            | SyntaxValue::BindingState(_)
            | SyntaxValue::BindingAccess(_)
            | SyntaxValue::Expression(_)
            | SyntaxValue::FloatOrder { .. }
            | SyntaxValue::Items(_) => TRIE_EMPTY,
        },
        SplitKey::FactCmpSpan {
            property,
            op,
            bound,
            next,
        } => match tree.fact(cur, *property)? {
            SyntaxValue::Number(num) => {
                let lhs = i64::from(num);
                let rhs = match bound {
                    SpanBound::Start => i64::from(cur_facts.span.start.0),
                    SpanBound::End => i64::from(cur_facts.span.end.0),
                };
                let ok = match op {
                    Comparison::Less => lhs < rhs,
                    Comparison::AtMost => lhs <= rhs,
                    Comparison::Greater => lhs > rhs,
                    Comparison::AtLeast => lhs >= rhs,
                    Comparison::Equal
                    | Comparison::Unequal
                    | Comparison::Matches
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
                if ok { *next } else { TRIE_EMPTY }
            }
            SyntaxValue::Absent
            | SyntaxValue::Text(_)
            | SyntaxValue::PatternStatus(_)
            | SyntaxValue::BindingState(_)
            | SyntaxValue::BindingAccess(_)
            | SyntaxValue::Expression(_)
            | SyntaxValue::FloatOrder { .. }
            | SyntaxValue::Items(_) => TRIE_EMPTY,
        },
        SplitKey::Tag(_)
        | SplitKey::Text(_)
        | SplitKey::StaticName(_)
        | SplitKey::QualifiedName(_)
        | SplitKey::BindingState(_)
        | SplitKey::BindingAccess(_)
        | SplitKey::BindingKind(_)
        | SplitKey::BindingTargetText(_)
        | SplitKey::BindingTarget(_)
        | SplitKey::Op(_)
        | SplitKey::ParentKind(_)
        | SplitKey::HasByte { .. }
        | SplitKey::HasSemanticEdge { .. } => TRIE_EMPTY,
    })
}

/// Evaluate a trie `SplitKey` against `cur` and return the matching child trie identifier.
#[inline]
pub(super) fn lookup_split<T>(
    tree: &T,
    input: &TrieDispatchInput<'_, T::Node>,
    key: &SplitKey,
    cur: T::Node,
    cur_facts: NodeFacts,
) -> Result<TrieId, WalkError>
where
    T: SyntaxTreeServicePort,
{
    Ok(match key {
        SplitKey::Tag(lut) => match cur_facts.tag {
            OperatorTag::Kind(tk) => kind_lut_get(lut, tk),
            OperatorTag::Absent => TRIE_EMPTY,
        },
        SplitKey::Text(branches) => {
            let bytes = if cur_facts.span == input.root_facts.span {
                input.nbytes
            } else {
                slice_span(input.source, cur_facts.span)?
            };
            text_trie_get(branches, bytes)
        }
        SplitKey::StaticName(branches) => tree
            .with_fact_bytes(cur, SyntaxProperty::StaticName, |bytes| {
                text_trie_get(branches, SourceBytes(bytes))
            })?
            .unwrap_or(TRIE_EMPTY),
        SplitKey::QualifiedName(branches) => tree
            .with_fact_bytes(cur, SyntaxProperty::QualifiedName, |bytes| {
                text_trie_get(branches, SourceBytes(bytes))
            })?
            .unwrap_or(TRIE_EMPTY),
        SplitKey::BindingKind(branches) => tree
            .with_fact_bytes(cur, SyntaxProperty::BindingKind, |bytes| {
                text_trie_get(branches, SourceBytes(bytes))
            })?
            .unwrap_or(TRIE_EMPTY),
        SplitKey::BindingTargetText(branches) => tree
            .with_fact_bytes(cur, SyntaxProperty::BindingTarget, |bytes| {
                text_trie_get(branches, SourceBytes(bytes))
            })?
            .unwrap_or(TRIE_EMPTY),
        SplitKey::Op(branches) => match tree.operator(cur) {
            NodeOperator::Present { span, .. } => {
                text_trie_get(branches, slice_span(input.source, span)?)
            }
            NodeOperator::Absent => TRIE_EMPTY,
        },
        SplitKey::ParentKind(lut) => input
            .ancestors
            .last()
            .map_or(TRIE_EMPTY, |par| kind_lut_get(lut, par.kind)),
        SplitKey::HasByte { byte, next } => {
            let bytes = if cur_facts.span == input.root_facts.span {
                input.nbytes
            } else {
                slice_span(input.source, cur_facts.span)?
            };
            if bytes.0.len() > MAX_TRIE_BYTE_SCAN || memchr::memchr(*byte, bytes.0).is_some() {
                *next
            } else {
                TRIE_EMPTY
            }
        }
        SplitKey::HasSemanticEdge { edge, next } => {
            if tree.has_semantic_edge(cur, *edge) == Flag::Raised {
                *next
            } else {
                TRIE_EMPTY
            }
        }
        SplitKey::BindingState(_) | SplitKey::BindingAccess(_) | SplitKey::BindingTarget(_) => {
            lookup_split_binding(tree, key, cur)?
        }
        SplitKey::FirstByte(_) | SplitKey::FactZero { .. } | SplitKey::FactCmpSpan { .. } => {
            lookup_split_numeric(tree, input, key, cur, cur_facts)?
        }
    })
}
