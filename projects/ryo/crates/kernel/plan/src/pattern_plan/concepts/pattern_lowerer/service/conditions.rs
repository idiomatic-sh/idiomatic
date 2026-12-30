//! Lower written `where` comparisons, flow path queries, and `or` disjunction groups.

use super::conditions_leaf;
use super::conditions_scalar;
use super::conditions_series;
use super::scalar_domain;
use crate::pattern_lower::types::{ConditionEnv, ScalarDomain};
use crate::pattern_plan::constants as words;
use crate::pattern_plan::types::{
    BoundInstructionSelector, BoundPathQuery, Comparison, MatchCondition, MatchProperty,
    MatchValue, OrBranches, PatternFault,
};
use ryo_relations::description::schema::{FlowOperator, FlowOperatorSpelling};
use ryo_relations::description::types::{KindBits, KindVocabulary, SyntaxProperty};
use ryo_relations::table::types::Count;
use ryo_ryoql::pattern::types::{PathQuery, WrittenComparison, WrittenOrBranches, WrittenValue};
use ryo_ryoql::query_tokens::types::WordText;
use std::collections::BTreeMap;

/// Resolve a written comparison operator against the right-hand operand shape.
fn bind_operator(operator: &WordText, right: &MatchValue) -> Result<Comparison, PatternFault> {
    let comparison = match operator.as_ref() {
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
        words::STARTS_WITH if scalar_domain::classify_domain(right) == ScalarDomain::Text => {
            Comparison::StartsWith
        }
        op if scalar_domain::classify_domain(right) == ScalarDomain::Text
            && op
                .strip_prefix(words::NOT)
                .is_some_and(|rest| rest.trim() == words::STARTS_WITH) =>
        {
            Comparison::NotStartsWith
        }
        words::ENDS_WITH if scalar_domain::classify_domain(right) == ScalarDomain::Text => {
            Comparison::EndsWith
        }
        op if scalar_domain::classify_domain(right) == ScalarDomain::Text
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
    Ok(comparison)
}

/// Lower one side of a `where` comparison (allowing top-level window aggregates or general scalars).
pub(super) fn bind_condition_side(
    value: &WrittenValue,
    env: &mut ConditionEnv<'_>,
) -> Result<MatchValue, PatternFault> {
    if let WrittenValue::Call(name, args) = value
        && matches!(name.as_ref(), words::MAX | words::COUNT_DISTINCT)
        && let [input] = args.as_slice()
    {
        let column = conditions_series::lower_series(input, env)?;
        Ok(if name.as_ref() == words::MAX {
            MatchValue::Maximum(column)
        } else {
            MatchValue::DistinctCount(column)
        })
    } else {
        conditions_scalar::lower_scalar(value, env)
    }
}

/// Validate and lower a control-flow `PathQuery` against `vocabulary`.
fn check_path_query(
    query: &PathQuery,
    vocabulary: &KindVocabulary,
    node_count: Count,
) -> Result<BoundPathQuery, PatternFault> {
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
        let Ok(parsed) = FlowOperator::try_from(FlowOperatorSpelling::from(name.as_ref())) else {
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
    Ok(match query {
        PathQuery::Void => BoundPathQuery::Void,
        PathQuery::Before(targets, parent, child) => {
            let bound_targets = targets.iter().map(node).collect::<Result<Vec<_>, _>>()?;
            BoundPathQuery::Before(bound_targets, node(parent)?, node(child)?)
        }
        PathQuery::Count(test, selectors) => {
            let bound_selectors = selectors
                .iter()
                .map(|path| {
                    let bound_kinds = path.kinds.iter().map(node).collect::<Result<Vec<_>, _>>()?;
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
    })
}

/// Type-check and lower one written `where` comparison predicate.
pub(super) fn bind_condition(
    test: &WrittenComparison,
    env: &mut ConditionEnv<'_>,
) -> Result<MatchCondition, PatternFault> {
    if let (WrittenValue::Property(owner, key), WrittenValue::Path(query)) =
        (&test.left, &test.right)
        && key.as_ref() == words::FLOW_PATH
        && test.operator.as_ref() == words::EQUAL
    {
        let bound_query = check_path_query(query, env.vocabulary, env.node_count)?;
        return Ok(MatchCondition {
            left: MatchValue::Read(
                conditions_leaf::assign_slot(env.names, env.aliases, owner),
                MatchProperty::Fact(SyntaxProperty::FlowPath),
            ),
            comparison: Comparison::Equal,
            right: MatchValue::Path(bound_query),
        });
    }
    let left = bind_condition_side(&test.left, env)?;
    let right = bind_condition_side(&test.right, env)?;
    let left_domain = scalar_domain::classify_domain(&left);
    if left_domain != scalar_domain::classify_domain(&right) {
        return Err(PatternFault::Element);
    }
    let comparison = bind_operator(&test.operator, &right)?;
    if left_domain == ScalarDomain::Expression
        && !matches!(comparison, Comparison::Equal | Comparison::Unequal)
    {
        return Err(PatternFault::Element);
    }
    if matches!(left_domain, ScalarDomain::Tuple(_)) {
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
                .any(|item| scalar_domain::classify_domain(item) != ScalarDomain::Text)
            {
                return Err(PatternFault::Element);
            }
        } else if !matches!(comparison, Comparison::Equal | Comparison::Unequal) {
            return Err(PatternFault::Element);
        } else {
            // Tuple equality or inequality with matching arity is permitted.
        }
    }
    Ok(MatchCondition {
        left,
        comparison,
        right,
    })
}

/// Lower parenthesized `or` condition groups into typed `OrBranches`.
pub(super) fn bind_or_groups(
    groups: &[WrittenOrBranches],
    env: &mut ConditionEnv<'_>,
) -> Result<Vec<OrBranches>, PatternFault> {
    groups
        .iter()
        .map(|group| {
            let branches = group
                .0
                .iter()
                .map(|branch| {
                    branch
                        .iter()
                        .map(|test| bind_condition(test, env))
                        .collect::<Result<Vec<_>, _>>()
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(OrBranches(branches))
        })
        .collect()
}
