//! Trie lookup and split-key dispatch helpers for `DecisionDagService`.

use crate::direct_match::concepts::decision_dag::interface::DecisionDagInput;
use crate::direct_match::concepts::screener::types::ActiveScreenView;
use crate::direct_match::concepts::vm_ir::schema::{TRIE_EMPTY, TrieId};
use crate::direct_match::concepts::vm_ir::trie::eval as trie_eval;
pub(super) use crate::direct_match::concepts::vm_ir::trie::eval::{
    ascii_mask_contains, kind_lut_get, live_or_empty, text_trie_get, trie_is_empty, trie_is_live,
};
use crate::direct_match::concepts::vm_ir::trie::{KindLut, SpanBound, SplitKey};
use crate::direct_match::schema::SourceBytes;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{SyntaxItemKey, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeFacts, NodeOperator, OperatorTag};
use ryo_language::{ByteSpan, Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::Comparison;

/// Maximum span length scanned inline for `SplitKey::HasByte`.
const MAX_TRIE_BYTE_SCAN: usize = 4096;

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

/// Return `Flag::Raised` iff every non-wildcard branch of `lut` is dead for this file.
#[inline]
pub(super) fn kind_lut_all_dead(active: ActiveScreenView<'_>, lut: &KindLut) -> Flag {
    trie_eval::kind_lut_all_dead(active.admitted_bits, active.trie_live, lut)
}

/// Return `Flag::Raised` if every constrained branch of `key` is dead for this file,
/// allowing the cursor to skip `tree.fact()` / `with_fact_bytes()` / `has_semantic_edge()` / byte scanning completely.
#[inline]
pub(super) fn split_branches_all_dead(active: ActiveScreenView<'_>, key: &SplitKey) -> Flag {
    trie_eval::split_branches_all_dead(active.admitted_bits, active.trie_live, key)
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
        | SplitKey::HasSemanticEdge { .. }
        | SplitKey::NotInText { .. }
        | SplitKey::NotInStaticName { .. } => TRIE_EMPTY,
    })
}

/// Evaluate numeric and first-byte `SplitKey` variants (`FirstByte`, `FactZero`, `FactCmpSpan`).
#[inline]
fn lookup_split_numeric<T>(
    tree: &T,
    input: &DecisionDagInput<'_, T::Node>,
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
        | SplitKey::HasSemanticEdge { .. }
        | SplitKey::NotInText { .. }
        | SplitKey::NotInStaticName { .. } => TRIE_EMPTY,
    })
}

/// Report whether evaluating `key` requires materialized `NodeFacts` (`tree.node(cur)`).
#[inline]
pub(super) const fn split_needs_facts(key: &SplitKey) -> Flag {
    let needs = matches!(
        key,
        SplitKey::Tag(_)
            | SplitKey::Text(_)
            | SplitKey::NotInText { .. }
            | SplitKey::FirstByte(_)
            | SplitKey::HasByte { .. }
            | SplitKey::FactCmpSpan { .. }
    );
    if needs { Flag::Raised } else { Flag::Lowered }
}

/// Evaluate a fact-free `SplitKey` against `cur` without calling `tree.node(cur)`.
#[inline]
pub(super) fn lookup_split_node_only<T>(
    tree: &T,
    input: &DecisionDagInput<'_, T::Node>,
    key: &SplitKey,
    cur: T::Node,
) -> Result<TrieId, WalkError>
where
    T: SyntaxTreeServicePort,
{
    Ok(match key {
        SplitKey::StaticName(branches) => tree
            .with_fact_bytes(cur, SyntaxProperty::StaticName, |bytes| {
                text_trie_get(branches, SourceBytes(bytes))
            })?
            .unwrap_or(TRIE_EMPTY),
        SplitKey::NotInStaticName { excluded, next } => tree
            .with_fact_bytes(cur, SyntaxProperty::StaticName, |bytes| {
                if trie_is_empty(text_trie_get(excluded, SourceBytes(bytes))) == Flag::Raised {
                    *next
                } else {
                    TRIE_EMPTY
                }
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
        SplitKey::HasSemanticEdge { edge, next } => {
            if tree.has_semantic_edge(cur, *edge) == Flag::Raised {
                *next
            } else {
                TRIE_EMPTY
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
        SplitKey::BindingState(_) | SplitKey::BindingAccess(_) | SplitKey::BindingTarget(_) => {
            lookup_split_binding(tree, key, cur)?
        }
        SplitKey::Tag(_)
        | SplitKey::Text(_)
        | SplitKey::NotInText { .. }
        | SplitKey::FirstByte(_)
        | SplitKey::HasByte { .. }
        | SplitKey::FactCmpSpan { .. } => TRIE_EMPTY,
    })
}

/// Evaluate a trie `SplitKey` against `cur` and return the matching child trie identifier.
#[inline]
pub(super) fn lookup_split<T>(
    tree: &T,
    input: &DecisionDagInput<'_, T::Node>,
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
        SplitKey::NotInText { excluded, next } => {
            let bytes = if cur_facts.span == input.root_facts.span {
                input.nbytes
            } else {
                slice_span(input.source, cur_facts.span)?
            };
            if trie_is_empty(text_trie_get(excluded, bytes)) == Flag::Raised {
                *next
            } else {
                TRIE_EMPTY
            }
        }
        SplitKey::NotInStaticName { excluded, next } => tree
            .with_fact_bytes(cur, SyntaxProperty::StaticName, |bytes| {
                if trie_is_empty(text_trie_get(excluded, SourceBytes(bytes))) == Flag::Raised {
                    *next
                } else {
                    TRIE_EMPTY
                }
            })?
            .unwrap_or(TRIE_EMPTY),
        SplitKey::BindingState(_) | SplitKey::BindingAccess(_) | SplitKey::BindingTarget(_) => {
            lookup_split_binding(tree, key, cur)?
        }
        SplitKey::FirstByte(_) | SplitKey::FactZero { .. } | SplitKey::FactCmpSpan { .. } => {
            lookup_split_numeric(tree, input, key, cur, cur_facts)?
        }
    })
}
