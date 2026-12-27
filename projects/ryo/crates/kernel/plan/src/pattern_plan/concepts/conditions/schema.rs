//! Lower written scalar expressions, window series, and `where` comparisons.
mod scalar;
mod series;

pub(crate) use self::scalar::BoundScalar;
use self::series::BoundSeries;
use crate::pattern_plan::constants as words;
use crate::pattern_plan::schema::ScalarDomain;
use crate::pattern_plan::types::{
    BoundInstructionSelector, BoundPathQuery, Comparison, MatchCondition, MatchProperty,
    MatchValue, OrBranches, PatternFault,
};
use ryo_relations::description::types::KindBits;
use ryo_relations::description::types::{FlowOperator, KindVocabulary, SyntaxProperty};
use ryo_ryoql::pattern::types::{
    ConstDefinition, PathQuery, WrittenComparison, WrittenOrBranches, WrittenValue,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::collections::BTreeMap;

/// Shared compile-time environment for lowering `where` conditions and extents.
pub(crate) struct ConditionEnv<'a> {
    /// Dense slot table in order of allocation (`0` is the projected binding).
    pub(crate) names: &'a mut Vec<WordText>,
    /// Optional `contains_self` self-match alias map (`alias -> canonical`).
    pub(crate) aliases: &'a BTreeMap<WordText, WordText>,
    /// Declared `const` string-set or tuple-table aliases in this rule.
    pub(crate) consts: &'a [ConstDefinition],
    /// Provider kind vocabulary for resolving `ancestor_count` / `child_count`.
    pub(crate) vocabulary: &'a KindVocabulary,
    /// Boundary between grammar nodes and lexical tokens.
    pub(crate) node_count: Count,
}

/// Dense capture slot assigned to a variable name (resolving any `contains_self` self-alias).
pub(crate) struct AssignedSlot(pub(crate) Count);

impl From<(&mut Vec<WordText>, &BTreeMap<WordText, WordText>, &WordText)> for AssignedSlot {
    fn from(
        (names, aliases, name): (&mut Vec<WordText>, &BTreeMap<WordText, WordText>, &WordText),
    ) -> Self {
        let canonical = match aliases.get(name) {
            Some(target) => target,
            None => name,
        };
        if let Some(index) = names.iter().position(|other| other == canonical) {
            return Self(index.into());
        }
        names.push(canonical.clone());
        Self((names.len() - 1).into())
    }
}

/// Comparison operator resolved against the right-hand operand shape.
struct BoundOperator(Comparison);

impl TryFrom<(&str, &MatchValue)> for BoundOperator {
    type Error = PatternFault;

    fn try_from((operator, right): (&str, &MatchValue)) -> Result<Self, Self::Error> {
        let comparison = match operator {
            words::EQUAL => Comparison::Equal,
            words::UNEQUAL => Comparison::Unequal,
            words::LESS => Comparison::Less,
            words::AT_MOST => Comparison::AtMost,
            words::GREATER => Comparison::Greater,
            words::AT_LEAST => Comparison::AtLeast,
            words::MATCHES if matches!(right, MatchValue::Bytes(_)) => Comparison::Matches,
            words::EXCLUDES if matches!(right, MatchValue::Bytes(_)) => Comparison::Excludes,
            words::IN if matches!(right, MatchValue::ByteSet(_) | MatchValue::TupleSet(_)) => {
                Comparison::In
            }
            op if matches!(right, MatchValue::ByteSet(_) | MatchValue::TupleSet(_))
                && op
                    .strip_prefix(words::NOT)
                    .is_some_and(|rest| rest.trim() == words::IN) =>
            {
                Comparison::NotIn
            }
            words::STARTS_WITH if ScalarDomain::from(right) == ScalarDomain::Text => {
                Comparison::StartsWith
            }
            op if ScalarDomain::from(right) == ScalarDomain::Text
                && op
                    .strip_prefix(words::NOT)
                    .is_some_and(|rest| rest.trim() == words::STARTS_WITH) =>
            {
                Comparison::NotStartsWith
            }
            words::ENDS_WITH if ScalarDomain::from(right) == ScalarDomain::Text => {
                Comparison::EndsWith
            }
            op if ScalarDomain::from(right) == ScalarDomain::Text
                && op
                    .strip_prefix(words::NOT)
                    .is_some_and(|rest| rest.trim() == words::ENDS_WITH) =>
            {
                Comparison::NotEndsWith
            }
            words::GLOB if matches!(right, MatchValue::Bytes(_) | MatchValue::ByteSet(_)) => {
                Comparison::Glob
            }
            op if matches!(right, MatchValue::Bytes(_) | MatchValue::ByteSet(_))
                && op
                    .strip_prefix(words::NOT)
                    .is_some_and(|rest| rest.trim() == words::GLOB) =>
            {
                Comparison::NotGlob
            }
            _ => return Err(PatternFault::Element),
        };
        Ok(Self(comparison))
    }
}

/// One side of a `where` comparison (allowing top-level window aggregates or general scalars).
struct BoundConditionSide(MatchValue);

impl TryFrom<(&WrittenValue, &mut ConditionEnv<'_>)> for BoundConditionSide {
    type Error = PatternFault;

    fn try_from((value, env): (&WrittenValue, &mut ConditionEnv<'_>)) -> Result<Self, Self::Error> {
        let bound = if let WrittenValue::Call(name, args) = value
            && matches!(name.as_ref(), words::MAX | words::COUNT_DISTINCT)
            && let [input] = args.as_slice()
        {
            let column = BoundSeries::try_from((input, &mut *env))?.0;
            if name.as_ref() == words::MAX {
                MatchValue::Maximum(column)
            } else {
                MatchValue::DistinctCount(column)
            }
        } else {
            BoundScalar::try_from((value, env))?.0
        };
        Ok(Self(bound))
    }
}

/// Proof that every kind and operator in a flow `PathQuery` exists in `vocabulary`, lowered to `BoundPathQuery`.
struct CheckedPathQuery(BoundPathQuery);

impl TryFrom<(&PathQuery, &KindVocabulary, Count)> for CheckedPathQuery {
    type Error = PatternFault;

    fn try_from(
        (query, vocabulary, node_count): (&PathQuery, &KindVocabulary, Count),
    ) -> Result<Self, Self::Error> {
        let node = |name: &WordText| -> Result<KindBits, PatternFault> {
            let index = vocabulary
                .kinds
                .iter()
                .position(|word| word.as_ref() == name.as_ref())
                .ok_or_else(|| PatternFault::Kind(name.clone()))?;
            if index >= usize::from(node_count) {
                return Err(PatternFault::Element);
            }
            let Ok(raw) = u16::try_from(index) else {
                return Err(PatternFault::Range);
            };
            Ok(KindBits::from(raw))
        };
        let operator = |name: &WordText| -> Result<FlowOperator, PatternFault> {
            let Ok(parsed) = FlowOperator::parse(name.as_ref()) else {
                return Err(PatternFault::Element);
            };
            if vocabulary
                .fixed
                .iter()
                .any(|word| word.as_ref() == name.as_ref())
            {
                Ok(parsed)
            } else {
                Err(PatternFault::Element)
            }
        };
        let bound = match query {
            PathQuery::Void => BoundPathQuery::Void,
            PathQuery::Before(targets, parent, child) => {
                let bound_targets = targets.iter().map(node).collect::<Result<Vec<_>, _>>()?;
                BoundPathQuery::Before(bound_targets, node(parent)?, node(child)?)
            }
            PathQuery::Count(test, selectors) => {
                let bound_selectors = selectors
                    .iter()
                    .map(|path| {
                        let bound_kinds =
                            path.kinds.iter().map(node).collect::<Result<Vec<_>, _>>()?;
                        let bound_ops = path
                            .operators
                            .iter()
                            .map(|(&step, op_word)| Ok((step, operator(op_word)?)))
                            .collect::<Result<BTreeMap<_, _>, PatternFault>>()?;
                        Ok(BoundInstructionSelector {
                            kinds: bound_kinds,
                            operators: bound_ops,
                            selection: path.selection,
                        })
                    })
                    .collect::<Result<Vec<_>, PatternFault>>()?;
                BoundPathQuery::Count(*test, bound_selectors)
            }
        };
        Ok(Self(bound))
    }
}

/// Type-checked comparison lowered from a written `where` predicate.
pub(in crate::pattern_plan) struct BoundCondition(pub(in crate::pattern_plan) MatchCondition);

impl TryFrom<(&WrittenComparison, &mut ConditionEnv<'_>)> for BoundCondition {
    type Error = PatternFault;

    fn try_from(
        (test, env): (&WrittenComparison, &mut ConditionEnv<'_>),
    ) -> Result<Self, Self::Error> {
        if let (WrittenValue::Property(owner, key), WrittenValue::Path(query)) =
            (&test.left, &test.right)
            && key.as_ref() == words::FLOW_PATH
            && test.operator.as_ref() == words::EQUAL
        {
            let CheckedPathQuery(bound_query) =
                CheckedPathQuery::try_from((query, env.vocabulary, env.node_count))?;
            return Ok(Self(MatchCondition {
                left: MatchValue::Read(
                    AssignedSlot::from((&mut *env.names, env.aliases, owner)).0,
                    MatchProperty::Fact(SyntaxProperty::FlowPath),
                ),
                comparison: Comparison::Equal,
                right: MatchValue::Path(bound_query),
            }));
        }
        let left = BoundConditionSide::try_from((&test.left, &mut *env))?.0;
        let right = BoundConditionSide::try_from((&test.right, env))?.0;
        if ScalarDomain::from(&left) != ScalarDomain::from(&right) {
            return Err(PatternFault::Element);
        }
        let BoundOperator(comparison) = BoundOperator::try_from((test.operator.as_ref(), &right))?;
        if ScalarDomain::from(&left) == ScalarDomain::Expression
            && !matches!(comparison, Comparison::Equal | Comparison::Unequal)
        {
            return Err(PatternFault::Element);
        }
        if matches!(ScalarDomain::from(&left), ScalarDomain::Tuple(_)) {
            if matches!(left, MatchValue::TupleSet(_)) {
                return Err(PatternFault::Element);
            }
            if matches!(right, MatchValue::TupleSet(_)) {
                if !matches!(comparison, Comparison::In | Comparison::NotIn) {
                    return Err(PatternFault::Element);
                }
                let mut inner = &left;
                while let MatchValue::FirstInFile(sub) | MatchValue::PrevInFile(sub) = inner {
                    inner = sub;
                }
                let MatchValue::Tuple(items) = inner else {
                    return Err(PatternFault::Element);
                };
                if items
                    .iter()
                    .any(|it| ScalarDomain::from(it) != ScalarDomain::Text)
                {
                    return Err(PatternFault::Element);
                }
            } else if !matches!(comparison, Comparison::Equal | Comparison::Unequal) {
                return Err(PatternFault::Element);
            } else {
                // Tuple equality or inequality with matching arity is permitted.
            }
        }
        Ok(Self(MatchCondition {
            left,
            comparison,
            right,
        }))
    }
}

/// Parenthesized `or` condition groups lowered into typed `OrBranches`.
pub(in crate::pattern_plan) struct BoundOrGroups(pub(in crate::pattern_plan) Vec<OrBranches>);

impl TryFrom<(&[WrittenOrBranches], &mut ConditionEnv<'_>)> for BoundOrGroups {
    type Error = PatternFault;

    fn try_from(
        (groups, env): (&[WrittenOrBranches], &mut ConditionEnv<'_>),
    ) -> Result<Self, Self::Error> {
        let lowered = groups
            .iter()
            .map(|group| {
                let branches = group
                    .0
                    .iter()
                    .map(|branch| {
                        branch
                            .iter()
                            .map(|test| {
                                BoundCondition::try_from((test, &mut *env)).map(|bound| bound.0)
                            })
                            .collect::<Result<Vec<_>, _>>()
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(OrBranches(branches))
            })
            .collect::<Result<Vec<_>, PatternFault>>()?;
        Ok(Self(lowered))
    }
}
