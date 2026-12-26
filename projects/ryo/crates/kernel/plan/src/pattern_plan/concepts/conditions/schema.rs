//! Lower written scalar expressions, window series, and `where` comparisons.
use crate::pattern_plan::concepts::properties::schema::{ResolvedTupleSet, ResolvedWordSet};
use crate::pattern_plan::constants as words;
use crate::pattern_plan::schema::{BoundProperty, ScalarDomain};
use crate::pattern_plan::types::{
    Comparison, MatchCondition, MatchProperty, MatchValue, OrBranches, PatternFault, Series,
};
use ryo_relations::description::types::{KindVocabulary, SyntaxProperty};
use ryo_ryoql::pattern::types::{
    ConstDefinition, WrittenComparison, WrittenOrBranches, WrittenValue,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::KindBits;
use std::collections::BTreeMap;

/// Shared compile-time environment for lowering `where` conditions and extents.
pub(in crate::pattern_plan) struct ConditionEnv<'a> {
    /// Dense slot table in order of allocation (`0` is the projected binding).
    pub(in crate::pattern_plan) names: &'a mut Vec<WordText>,
    /// Optional `contains_self` self-match alias map (`alias -> canonical`).
    pub(in crate::pattern_plan) aliases: &'a BTreeMap<WordText, WordText>,
    /// Declared `const` string-set or tuple-table aliases in this rule.
    pub(in crate::pattern_plan) consts: &'a [ConstDefinition],
    /// Provider kind vocabulary for resolving `ancestor_count` / `child_count`.
    pub(in crate::pattern_plan) vocabulary: &'a KindVocabulary,
    /// Boundary between grammar nodes and lexical tokens.
    pub(in crate::pattern_plan) node_count: Count,
}

/// Dense capture slot assigned to a variable name (resolving any `contains_self` self-alias).
pub(in crate::pattern_plan) struct AssignedSlot(pub(in crate::pattern_plan) Count);

impl From<(&mut Vec<WordText>, &BTreeMap<WordText, WordText>, &WordText)> for AssignedSlot {
    fn from((names, aliases, name): (&mut Vec<WordText>, &BTreeMap<WordText, WordText>, &WordText)) -> Self {
        let canonical = aliases.get(name).unwrap_or(name);
        if let Some(index) = names.iter().position(|other| other == canonical) {
            return Self(index.into());
        }
        names.push(canonical.clone());
        Self((names.len() - 1).into())
    }
}

/// Whether a scalar expression contains any window or file-stream aggregate.
#[derive(Clone, Copy, PartialEq, Eq)]
enum WindowPresence {
    /// Pure row-local expression.
    Absent,
    /// Contains a window or file-stream aggregate.
    Present,
}

impl From<&MatchValue> for WindowPresence {
    fn from(value: &MatchValue) -> Self {
        let mut stack = vec![value];
        while let Some(cur) = stack.pop() {
            match cur {
                MatchValue::Maximum(_)
                | MatchValue::DistinctCount(_)
                | MatchValue::FirstInFile(_)
                | MatchValue::PrevInFile(_)
                | MatchValue::PriorCountInFile(_)
                | MatchValue::CountInFile(_) => return Self::Present,
                MatchValue::StripPrefix(inner, _)
                | MatchValue::StripSuffix(inner, _)
                | MatchValue::Lower(inner)
                | MatchValue::NaturalKey(inner)
                | MatchValue::CharLen(inner)
                | MatchValue::CountMatches(inner, _)
                | MatchValue::DistinctMatches(inner, _) => stack.push(inner),
                MatchValue::Tuple(items) => stack.extend(items.iter()),
                MatchValue::Concat(lhs, rhs)
                | MatchValue::Add(lhs, rhs)
                | MatchValue::Subtract(lhs, rhs) => {
                    stack.push(lhs);
                    stack.push(rhs);
                }
                MatchValue::Path(_)
                | MatchValue::Bytes(_)
                | MatchValue::ByteSet(_)
                | MatchValue::TupleSet(_)
                | MatchValue::Number(_)
                | MatchValue::Read(..)
                | MatchValue::Between(..)
                | MatchValue::LeadingGap(_)
                | MatchValue::TrailingGap(_)
                | MatchValue::AncestorCount(..)
                | MatchValue::ChildCount(..) => {}
            }
        }
        Self::Absent
    }
}

/// Proof that an expression is a non-nested numeric or text scalar eligible for window/stream lifting.
struct StreamEligible;

impl TryFrom<&MatchValue> for StreamEligible {
    type Error = PatternFault;

    fn try_from(value: &MatchValue) -> Result<Self, Self::Error> {
        if let MatchValue::Tuple(items) = value {
            if items.len() < 2 {
                return Err(PatternFault::Element);
            }
            for item in items {
                if matches!(item, MatchValue::Tuple(_)) {
                    return Err(PatternFault::Element);
                }
                let Self = Self::try_from(item)?;
            }
            return Ok(Self);
        }
        if WindowPresence::from(value) == WindowPresence::Present
            || ScalarDomain::from(value) == ScalarDomain::Expression
            || matches!(
                value,
                MatchValue::ByteSet(_)
                    | MatchValue::TupleSet(_)
                    | MatchValue::Path(_)
                    | MatchValue::Read(_, MatchProperty::Fact(SyntaxProperty::FlowPath))
            )
        {
            return Err(PatternFault::Element);
        }
        Ok(Self)
    }
}

/// Scalar domain produced by a window `Series`.
struct SeriesDomain(ScalarDomain);

impl From<&Series> for SeriesDomain {
    fn from(series: &Series) -> Self {
        Self(match series {
            Series::Value(expr) => ScalarDomain::from(expr.as_ref()),
            Series::Start(_)
            | Series::Column(_, _)
            | Series::Difference(_, _)
            | Series::PriorMax(_, _) => ScalarDomain::Number,
        })
    }
}

/// Resolved sorted node-kind list for `ancestor_count` / `child_count`.
struct BoundKindList(Vec<KindBits>);

impl TryFrom<(&[WrittenValue], &ConditionEnv<'_>)> for BoundKindList {
    type Error = PatternFault;

    fn try_from((items, env): (&[WrittenValue], &ConditionEnv<'_>)) -> Result<Self, Self::Error> {
        let mut kinds = Vec::with_capacity(items.len());
        for item in items {
            let WrittenValue::Bytes(word) = item else {
                return Err(PatternFault::Element);
            };
            let index = env
                .vocabulary
                .kinds
                .iter()
                .position(|kind| kind.as_ref() == word.as_ref())
                .ok_or_else(|| PatternFault::Kind(word.clone()))?;
            if index >= usize::from(env.node_count) {
                return Err(PatternFault::Element);
            }
            let Ok(code) = u16::try_from(index) else {
                return Err(PatternFault::Range);
            };
            kinds.push(KindBits::from(code));
        }
        kinds.sort_unstable();
        kinds.dedup();
        Ok(Self(kinds))
    }
}

/// Lowered unary/binary text scalar call (`len`, `lower`, `concat`, `strip_*`, `count_matches`, etc.).
struct BoundTextCall(MatchValue);

impl TryFrom<(&str, &[WrittenValue], &mut ConditionEnv<'_>)> for BoundTextCall {
    type Error = PatternFault;

    fn try_from(
        (function, args, env): (&str, &[WrittenValue], &mut ConditionEnv<'_>),
    ) -> Result<Self, Self::Error> {
        let bound = match (function, args) {
            (words::CONCAT, [first, rest @ ..]) if !rest.is_empty() => {
                let mut acc = BoundScalar::try_from((first, &mut *env))?.0;
                if ScalarDomain::from(&acc) != ScalarDomain::Text {
                    return Err(PatternFault::Element);
                }
                for arg in rest {
                    let next = BoundScalar::try_from((arg, &mut *env))?.0;
                    if ScalarDomain::from(&next) != ScalarDomain::Text {
                        return Err(PatternFault::Element);
                    }
                    acc = MatchValue::Concat(Box::new(acc), Box::new(next));
                }
                acc
            }
            (
                words::STRIP_PREFIX | words::STRIP_SUFFIX,
                [source, WrittenValue::Bytes(prefix)],
            ) => {
                let input = BoundScalar::try_from((source, &mut *env))?.0;
                if ScalarDomain::from(&input) != ScalarDomain::Text {
                    return Err(PatternFault::Element);
                }
                if function == words::STRIP_PREFIX {
                    MatchValue::StripPrefix(Box::new(input), prefix.clone())
                } else {
                    MatchValue::StripSuffix(Box::new(input), prefix.clone())
                }
            }
            (words::LEN | words::LOWER | words::NATURAL_KEY, [source]) => {
                let input = BoundScalar::try_from((source, &mut *env))?.0;
                if ScalarDomain::from(&input) != ScalarDomain::Text {
                    return Err(PatternFault::Element);
                }
                match function {
                    words::LEN => MatchValue::CharLen(Box::new(input)),
                    words::LOWER => MatchValue::Lower(Box::new(input)),
                    _ => MatchValue::NaturalKey(Box::new(input)),
                }
            }
            (
                words::COUNT_MATCHES | words::DISTINCT_MATCHES,
                [source, WrittenValue::Bytes(pattern)],
            ) => {
                let input = BoundScalar::try_from((source, &mut *env))?.0;
                if ScalarDomain::from(&input) != ScalarDomain::Text {
                    return Err(PatternFault::Element);
                }
                if function == words::COUNT_MATCHES {
                    MatchValue::CountMatches(Box::new(input), pattern.clone())
                } else {
                    MatchValue::DistinctMatches(Box::new(input), pattern.clone())
                }
            }
            _ => return Err(PatternFault::Element),
        };
        Ok(Self(bound))
    }
}

/// Lowered scalar call expression (`between`, `concat`, `len`, etc.).
struct BoundCall(MatchValue);

impl TryFrom<(&str, &[WrittenValue], &mut ConditionEnv<'_>)> for BoundCall {
    type Error = PatternFault;

    fn try_from(
        (function, args, env): (&str, &[WrittenValue], &mut ConditionEnv<'_>),
    ) -> Result<Self, Self::Error> {
        let bound = match (function, args) {
            (
                words::BETWEEN,
                [
                    WrittenValue::Property(lhs, first),
                    WrittenValue::Property(rhs, last),
                ],
            ) if first.as_ref() == words::TEXT && last.as_ref() == words::TEXT => {
                let left_slot = AssignedSlot::from((&mut *env.names, env.aliases, lhs)).0;
                let right_slot = AssignedSlot::from((&mut *env.names, env.aliases, rhs)).0;
                MatchValue::Between(left_slot, right_slot)
            }
            (
                words::LEADING_GAP | words::TRAILING_GAP,
                [WrittenValue::Property(bind, prop)],
            ) if prop.as_ref() == words::TEXT => {
                let slot = AssignedSlot::from((&mut *env.names, env.aliases, bind)).0;
                if function == words::LEADING_GAP {
                    MatchValue::LeadingGap(slot)
                } else {
                    MatchValue::TrailingGap(slot)
                }
            }
            (
                words::ANCESTOR_COUNT | words::CHILD_COUNT,
                [WrittenValue::Property(bind, prop), rest @ ..],
            ) if prop.as_ref() == words::TEXT && !rest.is_empty() => {
                let BoundKindList(kinds) = BoundKindList::try_from((rest, &*env))?;
                let slot = AssignedSlot::from((&mut *env.names, env.aliases, bind)).0;
                if function == words::ANCESTOR_COUNT {
                    MatchValue::AncestorCount(slot, kinds)
                } else {
                    MatchValue::ChildCount(slot, kinds)
                }
            }
            (
                words::FIRST_IN_FILE
                | words::PREV_IN_FILE
                | words::PRIOR_COUNT_IN_FILE
                | words::COUNT_IN_FILE,
                [source],
            ) => {
                let input = BoundScalar::try_from((source, &mut *env))?.0;
                let StreamEligible = StreamEligible::try_from(&input)?;
                match function {
                    words::FIRST_IN_FILE => MatchValue::FirstInFile(Box::new(input)),
                    words::PREV_IN_FILE => MatchValue::PrevInFile(Box::new(input)),
                    words::PRIOR_COUNT_IN_FILE => MatchValue::PriorCountInFile(Box::new(input)),
                    _ => MatchValue::CountInFile(Box::new(input)),
                }
            }
            _ => BoundTextCall::try_from((function, args, env))?.0,
        };
        Ok(Self(bound))
    }
}

/// Lowered scalar expression bound to dense capture slots.
struct BoundScalar(MatchValue);

impl TryFrom<(&WrittenValue, &mut ConditionEnv<'_>)> for BoundScalar {
    type Error = PatternFault;

    fn try_from(
        (value, env): (&WrittenValue, &mut ConditionEnv<'_>),
    ) -> Result<Self, Self::Error> {
        let bound = match value {
            WrittenValue::Path(_) => return Err(PatternFault::Element),
            WrittenValue::Bytes(text) => MatchValue::Bytes(text.clone()),
            WrittenValue::ByteSet(word_set) => {
                let ResolvedWordSet(values) = ResolvedWordSet::try_from((env.consts, word_set))?;
                MatchValue::ByteSet(values)
            }
            WrittenValue::Tuple(items) => {
                if items.len() < 2 {
                    return Err(PatternFault::Element);
                }
                let mut lowered = Vec::with_capacity(items.len());
                for item in items {
                    let bound_item = Self::try_from((item, &mut *env))?.0;
                    if !matches!(
                        ScalarDomain::from(&bound_item),
                        ScalarDomain::Text | ScalarDomain::Number
                    ) || matches!(bound_item, MatchValue::ByteSet(_))
                    {
                        return Err(PatternFault::Element);
                    }
                    lowered.push(bound_item);
                }
                MatchValue::Tuple(lowered)
            }
            WrittenValue::TupleSet(tuple_set) => {
                let ResolvedTupleSet(rows) = ResolvedTupleSet::try_from((env.consts, tuple_set))?;
                MatchValue::TupleSet(rows)
            }
            WrittenValue::Number(number) => MatchValue::Number(*number),
            WrittenValue::Property(name, word) => {
                let BoundProperty(prop) = BoundProperty::try_from(word)?;
                MatchValue::Read(AssignedSlot::from((&mut *env.names, env.aliases, name)).0, prop)
            }
            WrittenValue::Add(lhs, rhs) | WrittenValue::Subtract(lhs, rhs) => {
                let left = Box::new(Self::try_from((lhs.as_ref(), &mut *env))?.0);
                let right = Box::new(Self::try_from((rhs.as_ref(), &mut *env))?.0);
                if ScalarDomain::from(left.as_ref()) != ScalarDomain::Number
                    || ScalarDomain::from(right.as_ref()) != ScalarDomain::Number
                {
                    return Err(PatternFault::Element);
                }
                if matches!(value, WrittenValue::Add(..)) {
                    MatchValue::Add(left, right)
                } else {
                    MatchValue::Subtract(left, right)
                }
            }
            WrittenValue::Call(function, args) => {
                BoundCall::try_from((function.as_ref(), args.as_slice(), env))?.0
            }
        };
        Ok(Self(bound))
    }
}

/// Window series (numeric or text) bound to dense capture slots.
struct BoundSeries(Series);

impl TryFrom<(&WrittenValue, &mut ConditionEnv<'_>)> for BoundSeries {
    type Error = PatternFault;

    fn try_from(
        (value, env): (&WrittenValue, &mut ConditionEnv<'_>),
    ) -> Result<Self, Self::Error> {
        if let WrittenValue::Subtract(lhs, rhs) = value {
            let left = Self::try_from((lhs.as_ref(), &mut *env))?.0;
            let right = Self::try_from((rhs.as_ref(), &mut *env))?.0;
            if SeriesDomain::from(&left).0 != ScalarDomain::Number
                || SeriesDomain::from(&right).0 != ScalarDomain::Number
            {
                return Err(PatternFault::Element);
            }
            return Ok(Self(Series::Difference(Box::new(left), Box::new(right))));
        }
        if let WrittenValue::Call(name, args) = value
            && name.as_ref() == words::PRIOR_MAX
            && let [values, keys] = args.as_slice()
        {
            let left = Self::try_from((values, &mut *env))?.0;
            let right = Self::try_from((keys, &mut *env))?.0;
            if SeriesDomain::from(&left).0 != ScalarDomain::Number
                || SeriesDomain::from(&right).0 != ScalarDomain::Number
            {
                return Err(PatternFault::Element);
            }
            return Ok(Self(Series::PriorMax(Box::new(left), Box::new(right))));
        }
        if let WrittenValue::Property(..) = value {
            let column = BoundScalar::try_from((value, &mut *env))?.0;
            if let MatchValue::Read(slot, MatchProperty::Start) = column {
                return Ok(Self(Series::Start(slot)));
            }
            if ScalarDomain::from(&column) == ScalarDomain::Number
                && let MatchValue::Read(slot, MatchProperty::Fact(field)) = column
            {
                return Ok(Self(Series::Column(slot, field)));
            }
            let StreamEligible = StreamEligible::try_from(&column)?;
            return Ok(Self(Series::Value(Box::new(column))));
        }
        let scalar = BoundScalar::try_from((value, env))?.0;
        let StreamEligible = StreamEligible::try_from(&scalar)?;
        Ok(Self(Series::Value(Box::new(scalar))))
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

    fn try_from(
        (value, env): (&WrittenValue, &mut ConditionEnv<'_>),
    ) -> Result<Self, Self::Error> {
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
            return Ok(Self(MatchCondition {
                left: MatchValue::Read(
                    AssignedSlot::from((&mut *env.names, env.aliases, owner)).0,
                    MatchProperty::Fact(SyntaxProperty::FlowPath),
                ),
                comparison: Comparison::Equal,
                right: MatchValue::Path(query.clone()),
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
        let mut lowered = Vec::with_capacity(groups.len());
        for group in groups {
            let mut branches = Vec::with_capacity(group.0.len());
            for branch in &group.0 {
                let mut conds = Vec::with_capacity(branch.len());
                for test in branch {
                    conds.push(BoundCondition::try_from((test, &mut *env))?.0);
                }
                branches.push(conds);
            }
            lowered.push(OrBranches(branches));
        }
        Ok(Self(lowered))
    }
}
