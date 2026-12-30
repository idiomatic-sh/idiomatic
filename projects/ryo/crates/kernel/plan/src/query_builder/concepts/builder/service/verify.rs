//! Vocabulary pre-indexing, path query lowering, tuple validation, test ordering, directive HIR verification, and error mapping.

use super::super::super::super::constants::{
    DIRECTIVE_ACTION_DISABLE, DIRECTIVE_ACTION_DISABLE_FLAT, DIRECTIVE_ACTION_DISABLE_SPAN,
    DIRECTIVE_ACTION_ENABLE, DIRECTIVE_ACTION_FILE, DIRECTIVE_ACTION_FILE_ANY,
    DIRECTIVE_ACTION_GROUP, DIRECTIVE_ACTION_LINES, DIRECTIVE_ACTION_NEXT, DIRECTIVE_ACTION_PREV,
    DIRECTIVE_ACTION_SAME,
};
use super::super::super::super::errors::QueryBuildError;
use super::super::super::super::types::{
    ColumnName, FlowOccurrence, FlowSelection, KindName, KindSelection, LiteralText, OperatorName,
    PathQuerySpec, QueryCaptureName, QueryFieldName, QueryRelationName,
};
use super::super::types::{BuilderTextSlice, DirectiveVerdict, TestCostTier, VocabIndex};
use crate::compare_plan::errors::ComparePlanError;
use crate::pattern_plan::types::{
    BoundInstructionSelector, BoundPathQuery, MatchElement, PatternFault, StructuralTest,
};
use regex_syntax::Parser as RegexParser;
use regex_syntax::hir::{Hir, HirKind};
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_relations::description::types::{FieldCode, KindBits, KindVocabulary};
use ryo_relations::table::types::Count;
use ryo_ryoql::pattern::types::{OccurrenceTest, WitnessSelection};
use ryo_ryoql::query_tokens::types::WordText;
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
    Ok(VocabIndex {
        kinds,
        fields,
        fixed_set,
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

/// Map a canonical `PatternFault` into a typed `QueryBuildError`.
pub(super) fn map_pattern_fault(fault: PatternFault) -> QueryBuildError {
    match fault {
        PatternFault::Kind(word) => QueryBuildError::UnknownKind(KindName::from(word.as_ref())),
        PatternFault::Field(word) => {
            QueryBuildError::UnknownField(QueryFieldName::from(word.as_ref()))
        }
        PatternFault::Binding(word) => {
            QueryBuildError::UnboundCapture(QueryCaptureName::from(word.as_ref()))
        }
        PatternFault::Duplicate(word) => {
            QueryBuildError::DuplicateCapture(QueryCaptureName::from(word.as_ref()))
        }
        PatternFault::Range => QueryBuildError::OutOfRange,
        other @ (PatternFault::Syntax(_)
        | PatternFault::Suppression(_)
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
        ComparePlanError::ReservedRelation(word)
        | ComparePlanError::DuplicateRelation(word)
        | ComparePlanError::SchemaMismatch(word)
        | ComparePlanError::UnknownRelation(word) => {
            QueryBuildError::InvalidRelation(QueryRelationName::from(word.as_ref()))
        }
        ComparePlanError::DuplicateColumn(word)
        | ComparePlanError::UnknownColumn(word)
        | ComparePlanError::InvalidExtractColumn(word) => {
            QueryBuildError::InvalidColumn(ColumnName::from(word.as_ref()))
        }
        ComparePlanError::DuplicateAlias(word) => {
            QueryBuildError::DuplicateCapture(QueryCaptureName::from(word.as_ref()))
        }
        ComparePlanError::UnknownAlias(word) => {
            QueryBuildError::UnboundCapture(QueryCaptureName::from(word.as_ref()))
        }
        ComparePlanError::InvalidExpression => QueryBuildError::InvalidExpression,
        other @ (ComparePlanError::Syntax(_)
        | ComparePlanError::DuplicateParam(_)
        | ComparePlanError::MissingParam(_)
        | ComparePlanError::UndeclaredParam(_)
        | ComparePlanError::ParamTypeMismatch(_)
        | ComparePlanError::UnknownConst(_)
        | ComparePlanError::MissingMatchClause) => QueryBuildError::Compare(other),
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

/// Resolve a slice of concrete syntax kind names into deduplicated `KindBits` in O(K) time.
pub(super) fn resolve_kind_list(
    index: &VocabIndex<'_>,
    element: MatchElement,
    names: &[KindName],
) -> Result<Vec<KindBits>, QueryBuildError> {
    if names.is_empty() {
        return Err(QueryBuildError::InvalidStructure);
    }
    let mut seen: FxHashSet<KindBits> =
        FxHashSet::with_capacity_and_hasher(names.len(), FxBuildHasher);
    let mut out = Vec::with_capacity(names.len());
    for name in names {
        let code = resolve_single_kind(index, element, name)?;
        if seen.insert(code) {
            out.push(code);
        }
    }
    Ok(out)
}

/// Resolve a `KindSelection` (`Any`, `Only`, `Except`) into concrete `KindBits`.
pub(super) fn resolve_kind_selection(
    index: &VocabIndex<'_>,
    element: MatchElement,
    selection: &KindSelection,
) -> Result<Vec<KindBits>, QueryBuildError> {
    match selection {
        KindSelection::Any => Ok(Vec::new()),
        KindSelection::Only(names) => resolve_kind_list(index, element, names),
        KindSelection::Except(excluded) => {
            if excluded.is_empty() {
                return Err(QueryBuildError::InvalidStructure);
            }
            let excluded_list = resolve_kind_list(index, element, excluded)?;
            let mut excluded_set: FxHashSet<KindBits> =
                FxHashSet::with_capacity_and_hasher(excluded_list.len(), FxBuildHasher);
            excluded_set.extend(excluded_list);
            let range = match element {
                MatchElement::Node => 0_usize..index.node_count.0,
                MatchElement::Token => index.node_count.0..index.total_kinds.0,
                MatchElement::Element => 0_usize..index.total_kinds.0,
                MatchElement::File | MatchElement::Line => {
                    return Err(QueryBuildError::InvalidStructure);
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
            Ok(allowed)
        }
    }
}

/// Resolve a grammar field name into its closed `FieldCode` in O(1) time.
pub(super) fn resolve_field(
    index: &VocabIndex<'_>,
    field: &QueryFieldName,
) -> Result<FieldCode, QueryBuildError> {
    let key = BuilderTextSlice(field.as_ref());
    match index.fields.get(&key) {
        Some(&code) => Ok(code),
        None => Err(QueryBuildError::UnknownField(QueryFieldName::from(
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

/// Lower one `PathQuerySpec` against `vocab_index`.
pub(super) fn lower_path_query(
    spec: &PathQuerySpec,
    vocab_index: &VocabIndex<'_>,
) -> Result<BoundPathQuery, QueryBuildError> {
    match spec {
        PathQuerySpec::Void => Ok(BoundPathQuery::Void),
        PathQuerySpec::Before {
            targets,
            child,
            parent,
        } => {
            let target_bits = resolve_kind_list(vocab_index, MatchElement::Node, targets)?;
            let child_bit = resolve_single_kind(vocab_index, MatchElement::Node, child)?;
            let parent_bit = resolve_single_kind(vocab_index, MatchElement::Node, parent)?;
            Ok(BoundPathQuery::Before(target_bits, child_bit, parent_bit))
        }
        PathQuerySpec::Count { test, selectors } => {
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
                    let kinds =
                        resolve_kind_list(vocab_index, MatchElement::Node, &sel.selector_kinds)?;
                    let kind_len = kinds.len();
                    let operators = sel
                        .selector_operators
                        .iter()
                        .map(|step_op| {
                            let idx = usize::from(step_op.step_index);
                            if idx >= kind_len {
                                return Err(QueryBuildError::OutOfRange);
                            }
                            Ok((Count(idx), step_op.operator))
                        })
                        .collect::<Result<BTreeMap<_, _>, _>>()?;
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
        | StructuralTest::OpSpelling(_)
        | StructuralTest::ExcludeOpSpelling(_) => TestCostTier::TagAndOp,
        StructuralTest::Line(_) | StructuralTest::LineHead => TestCostTier::Coordinate,
        StructuralTest::Source(_)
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
        DIRECTIVE_ACTION_GROUP
        | DIRECTIVE_ACTION_SAME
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

/// Verify via `regex-syntax` HIR that a comment directive regex parses and declares an action capture group.
pub(super) fn verify_directive_regex(pattern: BuilderTextSlice<'_>) -> DirectiveVerdict {
    let Ok(hir) = RegexParser::new().parse(pattern.0) else {
        return DirectiveVerdict::Invalid;
    };
    let mut stack: Vec<&Hir> = vec![&hir];
    while let Some(node) = stack.pop() {
        match node.kind() {
            HirKind::Capture(cap) => {
                if let Some(name) = cap.name.as_deref()
                    && is_directive_action_group(BuilderTextSlice(name)) == DirectiveVerdict::Valid
                {
                    return DirectiveVerdict::Valid;
                }
                stack.push(&cap.sub);
            }
            HirKind::Repetition(rep) => stack.push(&rep.sub),
            HirKind::Concat(items) | HirKind::Alternation(items) => {
                stack.extend(items.iter().rev());
            }
            HirKind::Empty | HirKind::Literal(_) | HirKind::Class(_) | HirKind::Look(_) => {}
        }
    }
    DirectiveVerdict::Invalid
}
