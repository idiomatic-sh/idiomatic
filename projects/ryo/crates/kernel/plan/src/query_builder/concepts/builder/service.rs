//! Profiled internal builder service delegating lowering and verification to helper modules.

use super::super::super::errors::{QueryBuildError, QueryPackBuildError};
use super::super::super::schema::{MultiQuerySpec, QuerySpec};
use super::super::super::types::{
    CaptureName, FactComparison, FactCondition, FactExpr, FactProperty, FactSeries, IntLiteral,
    KindName, LiteralText, PathQuery, RegexPattern,
};
use super::interface::BuilderServicePort;
use crate::compare_plan::concepts::compare_lowerer::interface::CompareLowererServicePort;
use crate::compare_plan::types::{QueryPlan, QueryPlans, RelationSchema};
use crate::pattern_lower::interface::PatternLowerServicePort;
use crate::pattern_plan::types::{MatchPlan, MatchPlans};
use instrumentation::{Instruments, PointName};
use ryo_relations::description::types::{KindVocabulary, ProviderCapabilities, SyntaxProperty};
use ryo_relations::table::types::Count;

mod lower_compare;
mod lower_compare_expr;
mod lower_compare_pred;
mod lower_expr;
mod lower_extract;
mod lower_filters;
mod lower_match;
mod lower_shape;
mod lower_tests;
mod verify;

/// Measured implementation of `BuilderServicePort`.
pub(super) struct BuilderService<PL, CL, I> {
    /// Canonical Stage-1 pattern finalizer port.
    pattern_lower: PL,
    /// Canonical Stage-1/Stage-2 admissibility and join-check port.
    compare_lower: CL,
    /// Exclusive measurement kit injected at construction.
    instruments: I,
}

impl<PL, CL, I> BuilderService<PL, CL, I>
where
    PL: PatternLowerServicePort,
    CL: CompareLowererServicePort,
    I: Instruments,
{
    /// Bind canonical lowerers and caller instrumentation.
    pub(super) const fn new(pattern_lower: PL, compare_lower: CL, instruments: I) -> Self {
        Self {
            pattern_lower,
            compare_lower,
            instruments,
        }
    }
}

impl<PL, CL, I> BuilderServicePort for BuilderService<PL, CL, I>
where
    PL: PatternLowerServicePort,
    CL: CompareLowererServicePort,
    I: Instruments,
{
    fn build_match(
        &self,
        spec: &QuerySpec,
        vocabulary: &KindVocabulary,
        node_count: Count,
        capabilities: ProviderCapabilities,
    ) -> Result<MatchPlan, QueryBuildError> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                self.build_match_plan(spec, vocabulary, node_count, capabilities)
            })
    }

    fn build_match_pack(
        &self,
        specs: &[QuerySpec],
        vocabulary: &KindVocabulary,
        node_count: Count,
        capabilities: ProviderCapabilities,
    ) -> Result<MatchPlans, QueryPackBuildError> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                self.build_match_pack_plans(specs, vocabulary, node_count, capabilities)
                    .map(MatchPlans)
            })
    }

    fn build_query(
        &self,
        spec: &MultiQuerySpec,
        vocabulary: &KindVocabulary,
        node_count: Count,
        hosted_schemas: &[RelationSchema],
        capabilities: ProviderCapabilities,
    ) -> Result<QueryPlan, QueryBuildError> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                self.build_multi_query_plan(
                    spec,
                    vocabulary,
                    node_count,
                    hosted_schemas,
                    capabilities,
                )
            })
    }

    fn build_query_pack(
        &self,
        specs: &[MultiQuerySpec],
        vocabulary: &KindVocabulary,
        node_count: Count,
        hosted_schemas: &[RelationSchema],
        capabilities: ProviderCapabilities,
    ) -> Result<QueryPlans, QueryPackBuildError> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                self.build_query_pack_plans(
                    specs,
                    vocabulary,
                    node_count,
                    hosted_schemas,
                    capabilities,
                )
                .map(QueryPlans)
            })
    }
}

impl FactExpr {
    /// Control-flow reachability predicate expression.
    #[must_use = "use the FactExpr inside a FactCondition"]
    pub const fn path(query: PathQuery) -> Self {
        Self::Path(query)
    }

    /// Read a provider `SyntaxProperty` on `capture`.
    #[must_use = "use the FactExpr inside a FactCondition or ExtractColumnSpec"]
    pub fn fact(capture: impl Into<CaptureName>, property: SyntaxProperty) -> Self {
        Self::Read(capture.into(), FactProperty::Fact(property))
    }

    /// Read any `FactProperty` on `capture`.
    #[must_use = "use the FactExpr inside a FactCondition or ExtractColumnSpec"]
    pub fn read(capture: impl Into<CaptureName>, property: FactProperty) -> Self {
        Self::Read(capture.into(), property)
    }

    /// Read exact source text of `capture`.
    #[must_use = "use the FactExpr inside a FactCondition or ExtractColumnSpec"]
    pub fn text_of(capture: impl Into<CaptureName>) -> Self {
        Self::Read(capture.into(), FactProperty::Text)
    }

    /// Constant UTF-8 literal text.
    #[must_use = "use the FactExpr inside a FactCondition or ExtractColumnSpec"]
    pub fn literal(value: impl Into<LiteralText>) -> Self {
        Self::Text(value.into())
    }

    /// Constant signed integer.
    #[must_use = "use the FactExpr inside a FactCondition or ExtractColumnSpec"]
    pub fn int(value: impl Into<IntLiteral>) -> Self {
        Self::Number(value.into())
    }

    /// Constant text set.
    #[must_use = "use the FactExpr inside a FactCondition"]
    pub fn text_set<I, T>(values: I) -> Self
    where
        I: IntoIterator<Item = T>,
        T: Into<LiteralText>,
    {
        Self::TextSet(values.into_iter().map(Into::into).collect())
    }

    /// Fixed-arity tuple of scalar expressions.
    #[must_use = "use the FactExpr inside a FactCondition"]
    pub fn tuple<I>(items: I) -> Self
    where
        I: IntoIterator<Item = Self>,
    {
        Self::Tuple(items.into_iter().collect())
    }

    /// Constant table of string tuples.
    #[must_use = "use the FactExpr inside a FactCondition"]
    pub fn tuple_set<I, R, S>(rows: I) -> Self
    where
        I: IntoIterator<Item = R>,
        R: IntoIterator<Item = S>,
        S: Into<LiteralText>,
    {
        Self::TupleSet(
            rows.into_iter()
                .map(|row| row.into_iter().map(Into::into).collect())
                .collect(),
        )
    }

    /// Source text slice strictly between two ordered captures.
    #[must_use = "use the FactExpr inside a FactCondition"]
    pub fn between(first: impl Into<CaptureName>, second: impl Into<CaptureName>) -> Self {
        Self::Between(first.into(), second.into())
    }

    /// ASCII whitespace gap immediately preceding `capture`.
    #[must_use = "use the FactExpr inside a FactCondition"]
    pub fn leading_gap(capture: impl Into<CaptureName>) -> Self {
        Self::LeadingGap(capture.into())
    }

    /// ASCII whitespace gap immediately following `capture`.
    #[must_use = "use the FactExpr inside a FactCondition"]
    pub fn trailing_gap(capture: impl Into<CaptureName>) -> Self {
        Self::TrailingGap(capture.into())
    }

    /// Count ancestors of `capture` matching any kind in `kinds`.
    #[must_use = "use the FactExpr inside a FactCondition"]
    pub fn ancestor_count<I, K>(capture: impl Into<CaptureName>, kinds: I) -> Self
    where
        I: IntoIterator<Item = K>,
        K: Into<KindName>,
    {
        Self::AncestorCount(capture.into(), kinds.into_iter().map(Into::into).collect())
    }

    /// Count direct children of `capture` matching any kind in `kinds`.
    #[must_use = "use the FactExpr inside a FactCondition"]
    pub fn child_count<I, K>(capture: impl Into<CaptureName>, kinds: I) -> Self
    where
        I: IntoIterator<Item = K>,
        K: Into<KindName>,
    {
        Self::ChildCount(capture.into(), kinds.into_iter().map(Into::into).collect())
    }

    /// Remove exact `prefix` from `self`.
    #[must_use = "use the FactExpr inside a FactCondition"]
    pub fn strip_prefix(self, prefix: impl Into<LiteralText>) -> Self {
        Self::StripPrefix(Box::new(self), prefix.into())
    }

    /// Remove exact `suffix` from `self`.
    #[must_use = "use the FactExpr inside a FactCondition"]
    pub fn strip_suffix(self, suffix: impl Into<LiteralText>) -> Self {
        Self::StripSuffix(Box::new(self), suffix.into())
    }

    /// Concatenate `self` with `rhs`.
    #[must_use = "use the FactExpr inside a FactCondition"]
    pub fn concat(self, rhs: Self) -> Self {
        Self::Concat(Box::new(self), Box::new(rhs))
    }

    /// Lowercase text transform of `self`.
    #[must_use = "use the FactExpr inside a FactCondition"]
    pub fn lower(self) -> Self {
        Self::Lower(Box::new(self))
    }

    /// Natural sort key encoding embedded ASCII digit runs numerically.
    #[must_use = "use the FactExpr inside a FactCondition"]
    pub fn natural_key(self) -> Self {
        Self::NaturalKey(Box::new(self))
    }

    /// Unicode scalar count of `self`.
    #[must_use = "use the FactExpr inside a FactCondition"]
    pub fn char_len(self) -> Self {
        Self::CharLen(Box::new(self))
    }

    /// Non-overlapping regex match count inside `self`.
    #[must_use = "use the FactExpr inside a FactCondition"]
    pub fn count_matches(self, pattern: impl Into<RegexPattern>) -> Self {
        Self::CountMatches(Box::new(self), pattern.into())
    }

    /// Distinct non-overlapping regex match count inside `self`.
    #[must_use = "use the FactExpr inside a FactCondition"]
    pub fn distinct_matches(self, pattern: impl Into<RegexPattern>) -> Self {
        Self::DistinctMatches(Box::new(self), pattern.into())
    }

    /// Value on the first surviving hit of this clause in file preorder.
    #[must_use = "use the FactExpr inside a FactCondition"]
    pub fn first_in_file(self) -> Self {
        Self::FirstInFile(Box::new(self))
    }

    /// Value on the immediately preceding hit of this clause in file preorder.
    #[must_use = "use the FactExpr inside a FactCondition"]
    pub fn prev_in_file(self) -> Self {
        Self::PrevInFile(Box::new(self))
    }

    /// Count of strictly earlier hits in file preorder with an equal value.
    #[must_use = "use the FactExpr inside a FactCondition"]
    pub fn prior_count_in_file(self) -> Self {
        Self::PriorCountInFile(Box::new(self))
    }

    /// Total count of all hits in the file with an equal value.
    #[must_use = "use the FactExpr inside a FactCondition"]
    pub fn count_in_file(self) -> Self {
        Self::CountInFile(Box::new(self))
    }

    /// Checked integer sum `self + rhs`.
    #[must_use = "use the FactExpr inside a FactCondition"]
    pub fn add(self, rhs: Self) -> Self {
        Self::Add(Box::new(self), Box::new(rhs))
    }

    /// Checked integer difference `self - rhs`.
    #[must_use = "use the FactExpr inside a FactCondition"]
    pub fn subtract(self, rhs: Self) -> Self {
        Self::Subtract(Box::new(self), Box::new(rhs))
    }

    /// Window maximum over a `FactSeries`.
    #[must_use = "use the window aggregate FactExpr inside a FactCondition"]
    pub const fn maximum(series: FactSeries) -> Self {
        Self::Maximum(series)
    }

    /// Window distinct count over a `FactSeries`.
    #[must_use = "use the window aggregate FactExpr inside a FactCondition"]
    pub const fn distinct_count(series: FactSeries) -> Self {
        Self::DistinctCount(series)
    }
}

impl FactCondition {
    /// Construct a general comparison condition.
    #[must_use = "attach the FactCondition to QueryClause::conditions or Selector::cond"]
    pub const fn comparing(lhs: FactExpr, op: FactComparison, rhs: FactExpr) -> Self {
        Self { lhs, op, rhs }
    }

    /// Construct an equality condition (`lhs = rhs`).
    #[must_use = "attach the FactCondition to QueryClause::conditions or Selector::cond"]
    pub const fn eq(lhs: FactExpr, rhs: FactExpr) -> Self {
        Self::comparing(lhs, FactComparison::Equal, rhs)
    }

    /// Construct an inequality condition (`lhs != rhs`).
    #[must_use = "attach the FactCondition to QueryClause::conditions or Selector::cond"]
    pub const fn ne(lhs: FactExpr, rhs: FactExpr) -> Self {
        Self::comparing(lhs, FactComparison::Unequal, rhs)
    }

    /// Construct a strictly-less-than condition (`lhs < rhs`).
    #[must_use = "attach the FactCondition to QueryClause::conditions or Selector::cond"]
    pub const fn lt(lhs: FactExpr, rhs: FactExpr) -> Self {
        Self::comparing(lhs, FactComparison::Less, rhs)
    }

    /// Construct a less-than-or-equal condition (`lhs <= rhs`).
    #[must_use = "attach the FactCondition to QueryClause::conditions or Selector::cond"]
    pub const fn le(lhs: FactExpr, rhs: FactExpr) -> Self {
        Self::comparing(lhs, FactComparison::AtMost, rhs)
    }

    /// Construct a strictly-greater-than condition (`lhs > rhs`).
    #[must_use = "attach the FactCondition to QueryClause::conditions or Selector::cond"]
    pub const fn gt(lhs: FactExpr, rhs: FactExpr) -> Self {
        Self::comparing(lhs, FactComparison::Greater, rhs)
    }

    /// Construct a greater-than-or-equal condition (`lhs >= rhs`).
    #[must_use = "attach the FactCondition to QueryClause::conditions or Selector::cond"]
    pub const fn ge(lhs: FactExpr, rhs: FactExpr) -> Self {
        Self::comparing(lhs, FactComparison::AtLeast, rhs)
    }
}
