//! Trie lookup and split-key dispatch helpers for `DecisionDagSessionService`.

use super::super::constants::MAX_TRIE_BYTE_SCAN;
use super::super::interface::{DecisionDagInput, DecisionDagServicePort};
use super::super::types::FactSpanInt;
use super::{DecisionDagSessionService, trie_eval};
use crate::direct_match::concepts::vm_ir::schema::{SourceBytes, TRIE_EMPTY, TrieId};
use crate::direct_match::concepts::vm_trie::schema::{
    FactRegexSplit, SplitKey, TextTrie, TrieSpanBound,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{SyntaxItemKey, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{
    NodeFacts, NodeOperator, OperatorTag, SyntaxFactBytesView,
};
use ryo_language::{ByteSpan, Flag, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::Comparison;

/// Evaluate an ordered integer comparison for `SplitKey::FactCmpSpan`.
#[inline]
fn cmp_span_bound(op: Comparison, lhs: FactSpanInt, bound: Offset) -> Flag {
    let rhs = i64::from(bound.0);
    let ok = match op {
        Comparison::Less => lhs.0 < rhs,
        Comparison::AtMost => lhs.0 <= rhs,
        Comparison::Greater => lhs.0 > rhs,
        Comparison::AtLeast => lhs.0 >= rhs,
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
    if ok { Flag::Raised } else { Flag::Lowered }
}

/// Slice a byte span out of `src`, returning `WalkError::Library` if out of bounds.
#[inline]
fn slice_span(src: SourceBytes<'_>, span: ByteSpan) -> Result<SourceBytes<'_>, WalkError> {
    let Ok(lo) = usize::try_from(span.start.0) else {
        return Err(WalkError::Library);
    };
    let Ok(hi) = usize::try_from(span.end.0) else {
        return Err(WalkError::Library);
    };
    src.0.get(lo..hi).map(SourceBytes).ok_or(WalkError::Library)
}

impl<Owner, T> DecisionDagSessionService<'_, Owner, T>
where
    Owner: DecisionDagServicePort,
    T: SyntaxTreeServicePort,
{
    /// Evaluate binding-fact `SplitKey` variants (`BindingState`, `BindingAccess`, `BindingTarget`).
    #[inline]
    fn lookup_split_binding(&self, key: &SplitKey, cur: T::Node) -> Result<TrieId, WalkError> {
        Ok(match key {
            SplitKey::BindingState(table) => {
                match self.tree.fact(cur, SyntaxProperty::BindingState)? {
                    SyntaxValue::BindingState(state) => match table.get(usize::from(state)) {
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
                }
            }
            SplitKey::BindingAccess(table) => {
                match self.tree.fact(cur, SyntaxProperty::BindingAccess)? {
                    SyntaxValue::BindingAccess(access) => match table.get(usize::from(access)) {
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
                }
            }
            SplitKey::BindingTarget(branches) => {
                match self.tree.fact(cur, SyntaxProperty::BindingTarget)? {
                    SyntaxValue::Text(target) => {
                        trie_eval::text_trie_get(branches, SourceBytes(target.as_bytes()))
                    }
                    SyntaxValue::Items(items) => {
                        let mut hit = TRIE_EMPTY;
                        for item in items {
                            if let SyntaxItemKey::Text(target) = &item.key {
                                let id = trie_eval::text_trie_get(
                                    branches,
                                    SourceBytes(target.as_bytes()),
                                );
                                if trie_eval::trie_is_empty(id) == Flag::Lowered {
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
            | SplitKey::NotInStaticName { .. }
            | SplitKey::NotInStringDecoded { .. }
            | SplitKey::FactRegex(_)
            | SplitKey::TextRegex(_)
            | SplitKey::ScopedGuards(_) => TRIE_EMPTY,
        })
    }

    /// Evaluate numeric and first-byte `SplitKey` variants (`FirstByte`, `FactZero`, `FactCmpSpan`).
    #[inline]
    fn lookup_split_numeric(
        &self,
        input: &DecisionDagInput<'_, T::Node>,
        key: &SplitKey,
        cur: T::Node,
        cur_facts: NodeFacts,
    ) -> Result<TrieId, WalkError> {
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
            SplitKey::FactZero { property, next } => match self.tree.fact(cur, *property)? {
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
            } => match self.tree.fact(cur, *property)? {
                SyntaxValue::Number(num) => {
                    let rhs = match bound {
                        TrieSpanBound::Start => cur_facts.span.start,
                        TrieSpanBound::End => cur_facts.span.end,
                    };
                    if cmp_span_bound(*op, FactSpanInt(i64::from(num)), rhs) == Flag::Raised {
                        *next
                    } else {
                        TRIE_EMPTY
                    }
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
            | SplitKey::NotInStaticName { .. }
            | SplitKey::NotInStringDecoded { .. }
            | SplitKey::FactRegex(_)
            | SplitKey::TextRegex(_)
            | SplitKey::ScopedGuards(_) => TRIE_EMPTY,
        })
    }

    /// Evaluate one positive `fact_bytes` `TextTrie` lookup without allocating on borrowed slices.
    #[inline]
    fn lookup_fact_text_trie(
        &self,
        cur: T::Node,
        prop: SyntaxProperty,
        branches: &TextTrie,
    ) -> Result<TrieId, WalkError> {
        let fact = self.tree.fact_bytes(cur, prop)?;
        Ok(match SyntaxFactBytesView::from(&fact) {
            SyntaxFactBytesView::Bytes(slice) => {
                trie_eval::text_trie_get(branches, SourceBytes(slice.into()))
            }
            SyntaxFactBytesView::Absent => TRIE_EMPTY,
        })
    }

    /// Evaluate one negated `fact_bytes` `TextTrie` exclusion check without allocating on borrowed slices.
    #[inline]
    fn lookup_fact_not_in_trie(
        &self,
        cur: T::Node,
        prop: SyntaxProperty,
        excluded: &TextTrie,
        next: TrieId,
    ) -> Result<TrieId, WalkError> {
        let fact = self.tree.fact_bytes(cur, prop)?;
        Ok(match SyntaxFactBytesView::from(&fact) {
            SyntaxFactBytesView::Bytes(slice)
                if trie_eval::trie_is_empty(trie_eval::text_trie_get(
                    excluded,
                    SourceBytes(slice.into()),
                )) == Flag::Raised =>
            {
                next
            }
            SyntaxFactBytesView::Bytes(_) | SyntaxFactBytesView::Absent => TRIE_EMPTY,
        })
    }

    /// Evaluate one borrowed-text fact regex/affix check without allocating on borrowed slices.
    #[inline]
    fn lookup_fact_regex(&self, cur: T::Node, split: &FactRegexSplit) -> Result<TrieId, WalkError> {
        let fact = self.tree.fact_bytes(cur, split.property)?;
        Ok(match SyntaxFactBytesView::from(&fact) {
            SyntaxFactBytesView::Bytes(slice)
                if trie_eval::regex_is_match(&split.regex, SourceBytes(slice.into()))
                    == split.expect_match =>
            {
                split.next
            }
            SyntaxFactBytesView::Bytes(_) | SyntaxFactBytesView::Absent => TRIE_EMPTY,
        })
    }

    /// Evaluate a fact-free `SplitKey` against `cur` without calling `tree.node(cur)`.
    #[inline]
    pub(super) fn lookup_split_node_only(
        &self,
        input: &DecisionDagInput<'_, T::Node>,
        key: &SplitKey,
        cur: T::Node,
    ) -> Result<TrieId, WalkError> {
        Ok(match key {
            SplitKey::StaticName(branches) => {
                self.lookup_fact_text_trie(cur, SyntaxProperty::StaticName, branches)?
            }
            SplitKey::QualifiedName(branches) => {
                self.lookup_fact_text_trie(cur, SyntaxProperty::QualifiedName, branches)?
            }
            SplitKey::BindingKind(branches) => {
                self.lookup_fact_text_trie(cur, SyntaxProperty::BindingKind, branches)?
            }
            SplitKey::BindingTargetText(branches) => {
                self.lookup_fact_text_trie(cur, SyntaxProperty::BindingTarget, branches)?
            }
            SplitKey::NotInStaticName { excluded, next } => {
                self.lookup_fact_not_in_trie(cur, SyntaxProperty::StaticName, excluded, *next)?
            }
            SplitKey::NotInStringDecoded { excluded, next } => {
                self.lookup_fact_not_in_trie(cur, SyntaxProperty::StringDecoded, excluded, *next)?
            }
            SplitKey::FactRegex(split) => self.lookup_fact_regex(cur, split)?,
            SplitKey::ScopedGuards(split) => {
                if (input.active_guards.0 & split.req) == split.req
                    && (input.active_guards.0 & split.forbid) == 0
                {
                    split.next
                } else {
                    TRIE_EMPTY
                }
            }
            SplitKey::Op(branches) => match self.tree.operator(cur) {
                NodeOperator::Present { span, .. } => {
                    trie_eval::text_trie_get(branches, slice_span(input.source, span)?)
                }
                NodeOperator::Absent => TRIE_EMPTY,
            },
            SplitKey::ParentKind(lut) => input
                .ancestors
                .last()
                .map_or(TRIE_EMPTY, |par| trie_eval::kind_lut_get(lut, par.kind)),
            SplitKey::HasSemanticEdge { edge, next } => {
                if self.tree.has_semantic_edge(cur, *edge) == Flag::Raised {
                    *next
                } else {
                    TRIE_EMPTY
                }
            }
            SplitKey::FactZero { property, next } => match self.tree.fact(cur, *property)? {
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
                self.lookup_split_binding(key, cur)?
            }
            SplitKey::Tag(_)
            | SplitKey::Text(_)
            | SplitKey::NotInText { .. }
            | SplitKey::TextRegex(_)
            | SplitKey::FirstByte(_)
            | SplitKey::HasByte { .. }
            | SplitKey::FactCmpSpan { .. } => TRIE_EMPTY,
        })
    }

    /// Evaluate a fact-requiring `SplitKey` (`Tag`, `Text`, `NotInText`, `FirstByte`, `HasByte`, `FactCmpSpan`).
    #[inline]
    pub(super) fn lookup_split(
        &self,
        input: &DecisionDagInput<'_, T::Node>,
        key: &SplitKey,
        cur: T::Node,
        cur_facts: NodeFacts,
    ) -> Result<TrieId, WalkError> {
        Ok(match key {
            SplitKey::Tag(lut) => match cur_facts.tag {
                OperatorTag::Kind(tk) => trie_eval::kind_lut_get(lut, tk),
                OperatorTag::Absent => TRIE_EMPTY,
            },
            SplitKey::Text(branches) => {
                let bytes = if cur_facts.span == input.root_facts.span {
                    input.nbytes
                } else {
                    slice_span(input.source, cur_facts.span)?
                };
                trie_eval::text_trie_get(branches, bytes)
            }
            SplitKey::NotInText { excluded, next } => {
                let bytes = if cur_facts.span == input.root_facts.span {
                    input.nbytes
                } else {
                    slice_span(input.source, cur_facts.span)?
                };
                if trie_eval::trie_is_empty(trie_eval::text_trie_get(excluded, bytes))
                    == Flag::Raised
                {
                    *next
                } else {
                    TRIE_EMPTY
                }
            }
            SplitKey::TextRegex(split) => {
                let bytes = if cur_facts.span == input.root_facts.span {
                    input.nbytes
                } else {
                    slice_span(input.source, cur_facts.span)?
                };
                if trie_eval::regex_is_match(&split.regex, bytes) == split.expect_match {
                    split.next
                } else {
                    TRIE_EMPTY
                }
            }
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
            SplitKey::FirstByte(_) | SplitKey::FactCmpSpan { .. } => {
                self.lookup_split_numeric(input, key, cur, cur_facts)?
            }
            SplitKey::StaticName(_)
            | SplitKey::NotInStaticName { .. }
            | SplitKey::NotInStringDecoded { .. }
            | SplitKey::FactRegex(_)
            | SplitKey::ScopedGuards(_)
            | SplitKey::QualifiedName(_)
            | SplitKey::BindingKind(_)
            | SplitKey::BindingTargetText(_)
            | SplitKey::BindingState(_)
            | SplitKey::BindingAccess(_)
            | SplitKey::BindingTarget(_)
            | SplitKey::Op(_)
            | SplitKey::ParentKind(_)
            | SplitKey::HasSemanticEdge { .. }
            | SplitKey::FactZero { .. } => TRIE_EMPTY,
        })
    }
}
