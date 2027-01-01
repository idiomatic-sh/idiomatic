//! Vocabulary pre-indexing, path query lowering, tuple validation, test ordering, directive HIR verification, and error mapping.

use super::super::super::super::constants::{
    DIRECTIVE_ACTION_DISABLE, DIRECTIVE_ACTION_DISABLE_FLAT, DIRECTIVE_ACTION_DISABLE_SPAN,
    DIRECTIVE_ACTION_ENABLE, DIRECTIVE_ACTION_FILE, DIRECTIVE_ACTION_FILE_ANY,
    DIRECTIVE_ACTION_LINES, DIRECTIVE_ACTION_NEXT, DIRECTIVE_ACTION_PREV, DIRECTIVE_ACTION_SAME,
};
use super::super::super::super::errors::QueryBuildError;
use super::super::super::super::types::KindSelection;
use super::super::super::super::types::{
    AstFieldName, CaptureName, FlowOccurrence, FlowSelection, KindName, LiteralText, OperatorName,
    PathQuery,
};
use super::super::types::{
    BuilderTextSlice, DirectiveActionCont, DirectiveActionWork, DirectiveVerdict,
    ResolvedKindSelection, TestCostTier, VocabIndex,
};
use crate::compare_plan::errors::ComparePlanError;
use crate::pattern_plan::types::{
    BoundInstructionSelector, BoundPathQuery, MatchElement, OccurrenceTest, PatternFault,
    StructuralTest, WitnessSelection,
};
use regex_syntax::Parser as RegexParser;
use regex_syntax::hir::{Hir, HirKind};
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_relations::description::types::{FieldCode, KindBits, KindVocabulary, WordText};
use ryo_relations::table::types::Count;
use std::collections::BTreeMap;

/// Build O(1) lookup tables over `vocabulary` once per `build_match` / `build_query`.
pub(super) fn build_vocab_index(
    vocabulary: &KindVocabulary,
    node_count: Count,
) -> Result<VocabIndex<'_>, QueryBuildError> {
    let mut kinds = FxHashMap::with_capacity_and_hasher(vocabulary.kinds.len(), FxBuildHasher);
    for (pos, word) in vocabulary.kinds.iter().enumerate() {
        kinds.extend([(BuilderTextSlice(word.as_ref()), Count(pos))]);
    }
    let mut fields = FxHashMap::with_capacity_and_hasher(vocabulary.fields.len(), FxBuildHasher);
    for (pos, word) in vocabulary.fields.iter().enumerate() {
        let code = u16::try_from(pos)
            .map(FieldCode::from)
            .map_err(|_| QueryBuildError::OutOfRange)?;
        fields.extend([(BuilderTextSlice(word.as_ref()), code)]);
    }
    let mut fixed_set = FxHashSet::with_capacity_and_hasher(vocabulary.fixed.len(), FxBuildHasher);
    for word in &vocabulary.fixed {
        fixed_set.extend([BuilderTextSlice(word.as_ref())]);
    }
    let mut extra_elements = FxHashSet::with_hasher(FxBuildHasher);
    for row in &vocabulary.grammar {
        let root_pos = usize::from(row.root);
        if root_pos >= node_count.0 {
            extra_elements.extend([Count(root_pos)]);
        }
    }
    Ok(VocabIndex {
        kinds,
        fields,
        fixed_set,
        extra_elements,
        total_kinds: Count(vocabulary.kinds.len()),
        node_count,
    })
}

/// Validate a non-empty constant tuple table (`arity >= 2` and uniform row width) and return its arity.
pub(super) fn validate_tuple_rows(rows: &[Vec<LiteralText>]) -> Result<Count, QueryBuildError> {
    let Some(first) = rows.first() else {
        return Err(QueryBuildError::InvalidExpression);
    };
    let arity = first.len();
    if arity < 2_usize || rows.iter().any(|row| row.len() != arity) {
        return Err(QueryBuildError::InvalidExpression);
    }
    Ok(Count(arity))
}

/// Reject wildcard (`Any`) and negated (`Except`) kind selections on root structural anchors.
pub(super) fn check_root_kind_selection(selection: &KindSelection) -> Result<(), QueryBuildError> {
    match selection {
        KindSelection::Any => Err(QueryBuildError::WildcardRootForbidden),
        KindSelection::Except(_) => Err(QueryBuildError::ExceptRootForbidden),
        KindSelection::Only(_) => Ok(()),
    }
}

/// Map a canonical `PatternFault` into a typed `QueryBuildError`.
pub(super) fn map_pattern_fault(fault: PatternFault) -> QueryBuildError {
    match fault {
        PatternFault::Kind(word) => QueryBuildError::UnknownKind(KindName::from(word.as_ref())),
        PatternFault::Field(word) => {
            QueryBuildError::UnknownField(AstFieldName::from(word.as_ref()))
        }
        PatternFault::Binding(word) => {
            QueryBuildError::UnboundCapture(CaptureName::from(word.as_ref()))
        }
        PatternFault::Duplicate(word) => {
            QueryBuildError::DuplicateCapture(CaptureName::from(word.as_ref()))
        }
        PatternFault::Range => QueryBuildError::OutOfRange,
        PatternFault::NearestNestingForbidden => QueryBuildError::NearestNestingForbidden,
        PatternFault::UpThenFanOutForbidden => QueryBuildError::UpThenFanOutForbidden,
        PatternFault::UnkeyedSiblingScanForbidden => QueryBuildError::UnkeyedSiblingScanForbidden,
        PatternFault::NestedDescendantScanForbidden => {
            QueryBuildError::NestedDescendantScanForbidden
        }
        PatternFault::UnboundedMultiDescendantForbidden => {
            QueryBuildError::UnboundedMultiDescendantForbidden
        }
        other @ (PatternFault::Suppression(_)
        | PatternFault::Definition(_)
        | PatternFault::Element) => QueryBuildError::Pattern(other),
    }
}

/// Map a canonical `ComparePlanError` into a typed `QueryBuildError`.
pub(super) fn map_compare_error(error: ComparePlanError) -> QueryBuildError {
    match error {
        ComparePlanError::Pattern(fault) => map_pattern_fault(fault),
        ComparePlanError::UnsupportedProperty(prop) => QueryBuildError::UnsupportedProperty(prop),
        ComparePlanError::UnindexableClause => QueryBuildError::UnindexableRoot,
        ComparePlanError::UnboundedJoin => QueryBuildError::UnboundedScanOrJoin,
        ComparePlanError::InvalidRegex(_) => QueryBuildError::InvalidPattern,
        ComparePlanError::InvalidExpression => QueryBuildError::InvalidExpression,
    }
}

/// Resolve one syntax kind name using O(1) lookup in `index` checking element-class boundaries.
pub(super) fn resolve_single_kind(
    index: &VocabIndex<'_>,
    element: MatchElement,
    name: &KindName,
) -> Result<KindBits, QueryBuildError> {
    let key = BuilderTextSlice(name.as_ref());
    let Some(&pos) = index.kinds.get(&key) else {
        return Err(QueryBuildError::UnknownKind(KindName::from(name.as_ref())));
    };
    let legal = match element {
        MatchElement::Node => pos.0 < index.node_count.0,
        MatchElement::Token => pos.0 >= index.node_count.0,
        MatchElement::Element => true,
        MatchElement::File | MatchElement::Line => false,
    };
    if !legal {
        return Err(QueryBuildError::InvalidStructure);
    }
    u16::try_from(pos.0)
        .map(KindBits::from)
        .map_err(|_| QueryBuildError::OutOfRange)
}

/// Resolve a non-empty unordered set of concrete syntax kind names into ascending-sorted deduplicated `KindBits`.
pub(super) fn resolve_kind_list_sorted(
    index: &VocabIndex<'_>,
    element: MatchElement,
    names: &[KindName],
) -> Result<Vec<KindBits>, QueryBuildError> {
    if names.is_empty() {
        return Err(QueryBuildError::InvalidStructure);
    }
    let mut out = Vec::with_capacity(names.len());
    for name in names {
        out.push(resolve_single_kind(index, element, name)?);
    }
    out.sort_unstable();
    out.dedup();
    Ok(out)
}

/// Resolve a non-empty ordered sequence of syntax kind names preserving order and multiplicity.
pub(super) fn resolve_kind_list_ordered(
    index: &VocabIndex<'_>,
    element: MatchElement,
    names: &[KindName],
) -> Result<Vec<KindBits>, QueryBuildError> {
    if names.is_empty() {
        return Err(QueryBuildError::InvalidStructure);
    }
    let mut out = Vec::with_capacity(names.len());
    for name in names {
        out.push(resolve_single_kind(index, element, name)?);
    }
    Ok(out)
}

/// Resolve a `KindSelection` and auto-infer its `MatchElement` directly from `index`:
/// - `KindSelection::Any` or all kinds in `0..node_count` -> `MatchElement::Node`
/// - All kinds in `node_count..total_kinds` -> `MatchElement::Token`
/// - Mixed node + token -> `MatchElement::Element`
pub(super) fn resolve_kind_selection_auto(
    index: &VocabIndex<'_>,
    selection: &KindSelection,
) -> Result<ResolvedKindSelection, QueryBuildError> {
    match selection {
        KindSelection::Any => Ok(ResolvedKindSelection {
            element: MatchElement::Node,
            kinds: Vec::new(),
        }),
        KindSelection::Only(names) => {
            if names.is_empty() {
                return Err(QueryBuildError::InvalidStructure);
            }
            let mut has_node = false;
            let mut has_token = false;
            let mut out = Vec::with_capacity(names.len());
            for name in names {
                let key = BuilderTextSlice(name.as_ref());
                let Some(&pos) = index.kinds.get(&key) else {
                    return Err(QueryBuildError::UnknownKind(KindName::from(name.as_ref())));
                };
                if pos.0 < index.node_count.0 {
                    has_node = true;
                } else if index.extra_elements.contains(&pos) {
                    has_node = true;
                    has_token = true;
                } else {
                    has_token = true;
                }
                let code = u16::try_from(pos.0)
                    .map(KindBits::from)
                    .map_err(|_| QueryBuildError::OutOfRange)?;
                out.push(code);
            }
            out.sort_unstable();
            out.dedup();
            let element = match (has_node, has_token) {
                (true, false) => MatchElement::Node,
                (false, true) => MatchElement::Token,
                (true, true) | (false, false) => MatchElement::Element,
            };
            Ok(ResolvedKindSelection {
                element,
                kinds: out,
            })
        }
        KindSelection::Except(excluded) => {
            if excluded.is_empty() {
                return Err(QueryBuildError::InvalidStructure);
            }
            let mut has_node = false;
            let mut has_token = false;
            let mut excluded_set: FxHashSet<KindBits> =
                FxHashSet::with_capacity_and_hasher(excluded.len(), FxBuildHasher);
            for name in excluded {
                let key = BuilderTextSlice(name.as_ref());
                let Some(&pos) = index.kinds.get(&key) else {
                    return Err(QueryBuildError::UnknownKind(KindName::from(name.as_ref())));
                };
                if pos.0 < index.node_count.0 {
                    has_node = true;
                } else if index.extra_elements.contains(&pos) {
                    has_node = true;
                    has_token = true;
                } else {
                    has_token = true;
                }
                let code = u16::try_from(pos.0)
                    .map(KindBits::from)
                    .map_err(|_| QueryBuildError::OutOfRange)?;
                excluded_set.extend([code]);
            }
            let (element, range) = match (has_node, has_token) {
                (true, false) => (MatchElement::Node, 0_usize..index.node_count.0),
                (false, true) => (MatchElement::Token, index.node_count.0..index.total_kinds.0),
                (true, true) | (false, false) => {
                    (MatchElement::Element, 0_usize..index.total_kinds.0)
                }
            };
            let mut allowed = Vec::with_capacity(range.len().saturating_sub(excluded_set.len()));
            for pos in range {
                let code = u16::try_from(pos)
                    .map(KindBits::from)
                    .map_err(|_| QueryBuildError::OutOfRange)?;
                if !excluded_set.contains(&code) {
                    allowed.push(code);
                }
            }
            if allowed.is_empty() {
                return Err(QueryBuildError::InvalidStructure);
            }
            Ok(ResolvedKindSelection {
                element,
                kinds: allowed,
            })
        }
    }
}

/// Resolve a grammar field name into its closed `FieldCode` in O(1) time.
pub(super) fn resolve_field(
    index: &VocabIndex<'_>,
    field: &AstFieldName,
) -> Result<FieldCode, QueryBuildError> {
    let key = BuilderTextSlice(field.as_ref());
    match index.fields.get(&key) {
        Some(&code) => Ok(code),
        None => Err(QueryBuildError::UnknownField(AstFieldName::from(
            field.as_ref(),
        ))),
    }
}

/// Validate non-empty operator spellings against `index.fixed_set` in O(K) time.
pub(super) fn resolve_operators(
    index: &VocabIndex<'_>,
    operators: &[OperatorName],
) -> Result<Vec<WordText>, QueryBuildError> {
    if operators.is_empty() {
        return Err(QueryBuildError::InvalidOperator);
    }
    let mut out = Vec::with_capacity(operators.len());
    for op in operators {
        let key = BuilderTextSlice(op.as_ref());
        if !index.fixed_set.contains(&key) {
            return Err(QueryBuildError::InvalidOperator);
        }
        out.push(WordText::from(op.as_ref()));
    }
    Ok(out)
}

/// Lower one `PathQuery` against `vocab_index`.
pub(super) fn lower_path_query(
    spec: &PathQuery,
    vocab_index: &VocabIndex<'_>,
) -> Result<BoundPathQuery, QueryBuildError> {
    match spec {
        PathQuery::Void => Ok(BoundPathQuery::Void),
        PathQuery::Before {
            targets,
            child,
            parent,
        } => {
            let target_bits = resolve_kind_list_sorted(vocab_index, MatchElement::Node, targets)?;
            let child_bit = resolve_single_kind(vocab_index, MatchElement::Node, child)?;
            let parent_bit = resolve_single_kind(vocab_index, MatchElement::Node, parent)?;
            Ok(BoundPathQuery::Before(target_bits, child_bit, parent_bit))
        }
        PathQuery::Count { test, selectors } => {
            if selectors.is_empty() {
                return Err(QueryBuildError::InvalidExpression);
            }
            let occ = match test {
                FlowOccurrence::Missing => OccurrenceTest::Missing,
                FlowOccurrence::Repeated => OccurrenceTest::Repeated,
                FlowOccurrence::Present => OccurrenceTest::Present,
                FlowOccurrence::Absent => OccurrenceTest::Absent,
            };
            let bound = selectors
                .iter()
                .map(|sel| {
                    let kinds = resolve_kind_list_ordered(
                        vocab_index,
                        MatchElement::Node,
                        &sel.selector_kinds,
                    )?;
                    let kind_len = kinds.len();
                    let mut operators = BTreeMap::new();
                    for step_op in &sel.selector_operators {
                        let idx = usize::from(step_op.step_index);
                        if idx >= kind_len {
                            return Err(QueryBuildError::OutOfRange);
                        }
                        let key = Count(idx);
                        if operators.contains_key(&key) {
                            return Err(QueryBuildError::InvalidExpression);
                        }
                        operators.extend([(key, step_op.operator)]);
                    }
                    let selection = match sel.selector_mode {
                        FlowSelection::All => WitnessSelection::All,
                        FlowSelection::At(pos) => WitnessSelection::At(Count(usize::from(pos))),
                    };
                    Ok(BoundInstructionSelector {
                        kinds,
                        operators,
                        selection,
                    })
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(BoundPathQuery::Count(occ, bound))
        }
    }
}

/// Classify a `StructuralTest` into its cheapest-first evaluation cost tier.
const fn test_cost_tier(test: &StructuralTest) -> TestCostTier {
    match test {
        StructuralTest::Tag(_)
        | StructuralTest::Op(_)
        | StructuralTest::ExcludeOp(_)
        | StructuralTest::OpSpelling(_)
        | StructuralTest::ExcludeOpSpelling(_) => TestCostTier::TagAndOp,
        StructuralTest::Line(_) | StructuralTest::LineHead => TestCostTier::Coordinate,
        StructuralTest::Source(_)
        | StructuralTest::ExcludeSource(_)
        | StructuralTest::SourceOneOf(_)
        | StructuralTest::ExcludeSourceOneOf(_)
        | StructuralTest::StartsWith(_)
        | StructuralTest::NotStartsWith(_)
        | StructuralTest::EndsWith(_)
        | StructuralTest::NotEndsWith(_) => TestCostTier::LiteralBytes,
        StructuralTest::Join { .. } => TestCostTier::InlineJoin,
        StructuralTest::Fact { .. } => TestCostTier::SyntaxFact,
        StructuralTest::Matches(_) | StructuralTest::Excludes(_) | StructuralTest::Capture(_) => {
            TestCostTier::Regex
        }
    }
}

/// Sort inline tests in cheapest-first evaluation order without auxiliary allocation.
pub(super) fn sort_tests_cheapest_first(tests: &mut [StructuralTest]) {
    tests.sort_unstable_by_key(test_cost_tier);
}

/// Match a regex capture group name against the closed set of recognized directive action groups.
fn is_directive_action_group(name: BuilderTextSlice<'_>) -> DirectiveVerdict {
    match name.0 {
        DIRECTIVE_ACTION_SAME
        | DIRECTIVE_ACTION_NEXT
        | DIRECTIVE_ACTION_PREV
        | DIRECTIVE_ACTION_LINES
        | DIRECTIVE_ACTION_FILE
        | DIRECTIVE_ACTION_FILE_ANY
        | DIRECTIVE_ACTION_DISABLE
        | DIRECTIVE_ACTION_DISABLE_SPAN
        | DIRECTIVE_ACTION_DISABLE_FLAT
        | DIRECTIVE_ACTION_ENABLE => DirectiveVerdict::Valid,
        _ => DirectiveVerdict::Invalid,
    }
}

/// Iteratively prove via regex HIR that EVERY accepting branch of `root` captures a recognized action group.
fn hir_always_captures_action(root: &Hir) -> DirectiveVerdict {
    let mut stack: Vec<DirectiveActionCont<'_>> = Vec::with_capacity(8_usize);
    let mut current = DirectiveActionWork::Eval(root);
    loop {
        match current {
            DirectiveActionWork::Eval(hir) => match hir.kind() {
                HirKind::Capture(cap) => {
                    if cap.name.as_deref().is_some_and(|name| {
                        is_directive_action_group(BuilderTextSlice(name)) == DirectiveVerdict::Valid
                    }) {
                        current = DirectiveActionWork::Return(DirectiveVerdict::Valid);
                    } else {
                        current = DirectiveActionWork::Eval(&cap.sub);
                    }
                }
                HirKind::Concat(subs) => {
                    if let Some((first, rest)) = subs.split_first() {
                        if !rest.is_empty() {
                            stack.push(DirectiveActionCont::Concat(rest));
                        }
                        current = DirectiveActionWork::Eval(first);
                    } else {
                        current = DirectiveActionWork::Return(DirectiveVerdict::Invalid);
                    }
                }
                HirKind::Alternation(subs) => {
                    if let Some((first, rest)) = subs.split_first() {
                        if !rest.is_empty() {
                            stack.push(DirectiveActionCont::Alt(rest));
                        }
                        current = DirectiveActionWork::Eval(first);
                    } else {
                        current = DirectiveActionWork::Return(DirectiveVerdict::Invalid);
                    }
                }
                HirKind::Repetition(rep) if rep.min >= 1_u32 => {
                    current = DirectiveActionWork::Eval(&rep.sub);
                }
                HirKind::Empty
                | HirKind::Literal(_)
                | HirKind::Class(_)
                | HirKind::Look(_)
                | HirKind::Repetition(_) => {
                    current = DirectiveActionWork::Return(DirectiveVerdict::Invalid);
                }
            },
            DirectiveActionWork::Return(captured) => {
                let Some(cont) = stack.pop() else {
                    return captured;
                };
                match cont {
                    DirectiveActionCont::Concat(rest) => {
                        if captured == DirectiveVerdict::Valid {
                            current = DirectiveActionWork::Return(DirectiveVerdict::Valid);
                        } else if let Some((next, tail)) = rest.split_first() {
                            if !tail.is_empty() {
                                stack.push(DirectiveActionCont::Concat(tail));
                            }
                            current = DirectiveActionWork::Eval(next);
                        } else {
                            current = DirectiveActionWork::Return(DirectiveVerdict::Invalid);
                        }
                    }
                    DirectiveActionCont::Alt(rest) => {
                        if captured == DirectiveVerdict::Invalid {
                            current = DirectiveActionWork::Return(DirectiveVerdict::Invalid);
                        } else if let Some((next, tail)) = rest.split_first() {
                            if !tail.is_empty() {
                                stack.push(DirectiveActionCont::Alt(tail));
                            }
                            current = DirectiveActionWork::Eval(next);
                        } else {
                            current = DirectiveActionWork::Return(DirectiveVerdict::Valid);
                        }
                    }
                }
            }
        }
    }
}

/// Verify via `regex-syntax` HIR that a comment directive regex parses and every accepting branch captures an action group.
pub(super) fn verify_directive_regex(pattern: BuilderTextSlice<'_>) -> DirectiveVerdict {
    let Ok(hir) = RegexParser::new().parse(pattern.0) else {
        return DirectiveVerdict::Invalid;
    };
    hir_always_captures_action(&hir)
}
