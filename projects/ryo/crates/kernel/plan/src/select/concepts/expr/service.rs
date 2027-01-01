//! Profiled `ExprServicePort` implementation and fluent `Expr`, `WindowSeries`, `Cond`, `CondGroup`, `Flow`, and `FlowStep` builders.

use super::interface::ExprServicePort;
use crate::query_builder::types::{
    FactComparison, FactCondition, FactDisjunction, FactExpr, FactSeries, FlowOccurrence,
    FlowSelection, FlowSelector, FlowStepOperator, IntLiteral, KindName, LiteralText, PathQuery,
    RegexPattern, RepeatCount,
};
use crate::select::types::{
    Cond, CondGroup, CountInput, DistinctBy, EmitValue, Expr, Flow, FlowOp, FlowStep, IntInput,
    KeyPair, MatchKey, MatchKeySide, NodeVar, NodeVarKind, PropRef, Property, SyntaxFact,
    TextInput, WindowSeries,
};
use instrumentation::{Instruments, PointName};
use ryo_relations::description::schema::FlowOperator;
use ryo_relations::description::types::SyntaxProperty;
use ryo_relations::table::types::Count;

/// Measured implementation of `ExprServicePort`.
pub(super) struct ExprService<I> {
    /// Exclusive measurement kit injected at construction.
    instruments: I,
}

impl<I> ExprService<I>
where
    I: Instruments,
{
    /// Bind caller instrumentation into the expression service.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I> ExprServicePort for ExprService<I>
where
    I: Instruments,
{
    fn into_condition(&self, cond: Cond) -> FactCondition {
        self.instruments
            .measure(PointName::from(module_path!()), || cond.inner)
    }
}

impl FlowStep {
    /// Start a control-flow instruction selector matching nested AST `kinds` across all witnesses.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn kinds(kinds: impl IntoIterator<Item = impl Into<TextInput>>) -> Self {
        Self {
            inner: FlowSelector {
                selector_kinds: kinds
                    .into_iter()
                    .map(|k| KindName::from(k.into().0))
                    .collect(),
                selector_operators: Vec::new(),
                selector_mode: FlowSelection::All,
            },
        }
    }
    /// Select only the zero-based witness at `index`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn at(mut self, index: impl Into<CountInput>) -> Self {
        self.inner.selector_mode = FlowSelection::At(RepeatCount::from(index.into().0));
        self
    }
    /// Pin closed `operator` at zero-based `step_index` in `kinds`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn with_op(mut self, step_index: impl Into<CountInput>, operator: FlowOp) -> Self {
        self.inner.selector_operators.push(FlowStepOperator {
            step_index: RepeatCount::from(step_index.into().0),
            operator: FlowOperator::from(operator),
        });
        self
    }
}

impl Flow {
    /// Match any control-flow path reaching an implicit or empty block end.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub const fn void() -> Self {
        Self {
            inner: PathQuery::Void,
        }
    }
    /// Match when any target kind occurs before `child` inside `parent`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn before(
        targets: impl IntoIterator<Item = impl Into<TextInput>>,
        child: impl Into<TextInput>,
        parent: impl Into<TextInput>,
    ) -> Self {
        Self {
            inner: PathQuery::Before {
                targets: targets
                    .into_iter()
                    .map(|t| KindName::from(t.into().0))
                    .collect(),
                child: KindName::from(child.into().0),
                parent: KindName::from(parent.into().0),
            },
        }
    }
    /// Match when no path establishes the witness or a normal path misses it.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn missing(steps: impl IntoIterator<Item = FlowStep>) -> Self {
        Self {
            inner: PathQuery::Count {
                test: FlowOccurrence::Missing,
                selectors: steps.into_iter().map(|step| step.inner).collect(),
            },
        }
    }
    /// Match when one path can observe the witness more than once.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn repeated(steps: impl IntoIterator<Item = FlowStep>) -> Self {
        Self {
            inner: PathQuery::Count {
                test: FlowOccurrence::Repeated,
                selectors: steps.into_iter().map(|step| step.inner).collect(),
            },
        }
    }
    /// Match when at least one witness is reachable.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn present(steps: impl IntoIterator<Item = FlowStep>) -> Self {
        Self {
            inner: PathQuery::Count {
                test: FlowOccurrence::Present,
                selectors: steps.into_iter().map(|step| step.inner).collect(),
            },
        }
    }
    /// Match when no matching witness is reachable.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn absent(steps: impl IntoIterator<Item = FlowStep>) -> Self {
        Self {
            inner: PathQuery::Count {
                test: FlowOccurrence::Absent,
                selectors: steps.into_iter().map(|step| step.inner).collect(),
            },
        }
    }
}

impl WindowSeries {
    /// Series of start byte offsets for `var` across correlated witnesses.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn start(var: NodeVar) -> Self {
        Self {
            inner: FactSeries::Start(var.capture_name()),
        }
    }
    /// Series of numeric syntax property values on `var` across correlated witnesses.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn column(var: NodeVar, property: SyntaxFact) -> Self {
        Self {
            inner: FactSeries::Column(var.capture_name(), SyntaxProperty::from(property)),
        }
    }
    /// Series evaluating `expr` per correlated witness row.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn value(expr: Expr) -> Self {
        Self {
            inner: FactSeries::Value(Box::new(expr.inner)),
        }
    }
    /// Row-wise difference `self - rhs`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn difference(self, rhs: Self) -> Self {
        Self {
            inner: FactSeries::Difference(Box::new(self.inner), Box::new(rhs.inner)),
        }
    }
    /// Running maximum of `values` over preceding rows ordered by `self`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn prior_max(self, values: Self) -> Self {
        Self {
            inner: FactSeries::PriorMax(Box::new(self.inner), Box::new(values.inner)),
        }
    }
}

impl Expr {
    /// Constant UTF-8 literal text expression.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn text(value: impl Into<TextInput>) -> Self {
        Self {
            inner: FactExpr::Text(LiteralText::from(value.into().0)),
        }
    }
    /// Constant UTF-8 text set expression.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn text_set(values: impl IntoIterator<Item = impl Into<TextInput>>) -> Self {
        Self {
            inner: FactExpr::TextSet(
                values
                    .into_iter()
                    .map(|v| LiteralText::from(v.into().0))
                    .collect(),
            ),
        }
    }
    /// Constant signed integer expression.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn num(value: impl Into<IntInput>) -> Self {
        Self {
            inner: FactExpr::Number(IntLiteral::from(value.into().0)),
        }
    }
    /// Read any [`Property`] on captured node `var`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn prop(var: NodeVar, property: Property) -> Self {
        Self {
            inner: FactExpr::Read(var.capture_name(), property.into_fact()),
        }
    }
    /// Read provider `SyntaxFact` on captured node `var`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn fact(var: NodeVar, property: SyntaxFact) -> Self {
        Self::prop(var, Property::Fact(property))
    }
    /// Read source text on captured node `var`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn text_of(var: NodeVar) -> Self {
        Self::prop(var, Property::Text)
    }
    /// Fixed-arity tuple of scalar expressions.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn tuple(items: impl IntoIterator<Item = Self>) -> Self {
        Self {
            inner: FactExpr::Tuple(items.into_iter().map(|item| item.inner).collect()),
        }
    }
    /// Constant table of string tuples.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn tuple_set<R>(rows: impl IntoIterator<Item = R>) -> Self
    where
        R: IntoIterator,
        R::Item: Into<TextInput>,
    {
        Self {
            inner: FactExpr::TupleSet(
                rows.into_iter()
                    .map(|row| {
                        row.into_iter()
                            .map(|s| LiteralText::from(s.into().0))
                            .collect()
                    })
                    .collect(),
            ),
        }
    }
    /// Source text slice strictly between two ordered captures.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn between(first: NodeVar, second: NodeVar) -> Self {
        Self {
            inner: FactExpr::Between(first.capture_name(), second.capture_name()),
        }
    }
    /// ASCII whitespace gap immediately preceding `var`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn leading_gap(var: NodeVar) -> Self {
        Self {
            inner: FactExpr::LeadingGap(var.capture_name()),
        }
    }
    /// ASCII whitespace gap immediately following `var`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn trailing_gap(var: NodeVar) -> Self {
        Self {
            inner: FactExpr::TrailingGap(var.capture_name()),
        }
    }
    /// Count ancestors of `var` matching any kind in `kinds`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn ancestor_count(
        var: NodeVar,
        kinds: impl IntoIterator<Item = impl Into<TextInput>>,
    ) -> Self {
        Self {
            inner: FactExpr::AncestorCount(
                var.capture_name(),
                kinds
                    .into_iter()
                    .map(|k| KindName::from(k.into().0))
                    .collect(),
            ),
        }
    }
    /// Count direct children of `var` matching any kind in `kinds`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn child_count(
        var: NodeVar,
        kinds: impl IntoIterator<Item = impl Into<TextInput>>,
    ) -> Self {
        Self {
            inner: FactExpr::ChildCount(
                var.capture_name(),
                kinds
                    .into_iter()
                    .map(|k| KindName::from(k.into().0))
                    .collect(),
            ),
        }
    }
    /// Control-flow reachability query expression.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn flow(flow: Flow) -> Self {
        Self {
            inner: FactExpr::Path(flow.inner),
        }
    }
    /// Window maximum over `series`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn maximum(series: WindowSeries) -> Self {
        Self {
            inner: FactExpr::Maximum(series.inner),
        }
    }
    /// Count of distinct values across `series`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn distinct_count(series: WindowSeries) -> Self {
        Self {
            inner: FactExpr::DistinctCount(series.inner),
        }
    }
    /// Remove exact `prefix` from `self`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn strip_prefix(self, prefix: impl Into<TextInput>) -> Self {
        Self {
            inner: FactExpr::StripPrefix(Box::new(self.inner), LiteralText::from(prefix.into().0)),
        }
    }
    /// Remove exact `suffix` from `self`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn strip_suffix(self, suffix: impl Into<TextInput>) -> Self {
        Self {
            inner: FactExpr::StripSuffix(Box::new(self.inner), LiteralText::from(suffix.into().0)),
        }
    }
    /// Concatenate `self` with `rhs`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn concat(self, rhs: Self) -> Self {
        Self {
            inner: FactExpr::Concat(Box::new(self.inner), Box::new(rhs.inner)),
        }
    }
    /// Lowercase text transform of `self`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn lower(self) -> Self {
        Self {
            inner: FactExpr::Lower(Box::new(self.inner)),
        }
    }
    /// Natural sort key encoding embedded ASCII digit runs numerically.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn natural_key(self) -> Self {
        Self {
            inner: FactExpr::NaturalKey(Box::new(self.inner)),
        }
    }
    /// Unicode scalar count of `self`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn char_len(self) -> Self {
        Self {
            inner: FactExpr::CharLen(Box::new(self.inner)),
        }
    }
    /// Non-overlapping regex match count inside `self`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn count_matches(self, pattern: impl Into<TextInput>) -> Self {
        Self {
            inner: FactExpr::CountMatches(
                Box::new(self.inner),
                RegexPattern::from(pattern.into().0),
            ),
        }
    }
    /// Distinct non-overlapping regex match count inside `self`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn distinct_matches(self, pattern: impl Into<TextInput>) -> Self {
        Self {
            inner: FactExpr::DistinctMatches(
                Box::new(self.inner),
                RegexPattern::from(pattern.into().0),
            ),
        }
    }
    /// Value on the first surviving hit of this clause in file preorder.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn first_in_file(self) -> Self {
        Self {
            inner: FactExpr::FirstInFile(Box::new(self.inner)),
        }
    }
    /// Value on the immediately preceding hit of this clause in file preorder.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn prev_in_file(self) -> Self {
        Self {
            inner: FactExpr::PrevInFile(Box::new(self.inner)),
        }
    }
    /// Count of strictly earlier hits in file preorder with an equal value.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn prior_count_in_file(self) -> Self {
        Self {
            inner: FactExpr::PriorCountInFile(Box::new(self.inner)),
        }
    }
    /// Total count of all hits in the file with an equal value.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn count_in_file(self) -> Self {
        Self {
            inner: FactExpr::CountInFile(Box::new(self.inner)),
        }
    }
    /// Checked integer sum `self + rhs`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn add(self, rhs: Self) -> Self {
        Self {
            inner: FactExpr::Add(Box::new(self.inner), Box::new(rhs.inner)),
        }
    }
    /// Checked integer difference `self - rhs`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn subtract(self, rhs: Self) -> Self {
        Self {
            inner: FactExpr::Subtract(Box::new(self.inner), Box::new(rhs.inner)),
        }
    }
    /// Equality condition `self == other`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn eq(self, other: Self) -> Cond {
        Cond {
            inner: FactCondition {
                lhs: self.inner,
                op: FactComparison::Equal,
                rhs: other.inner,
            },
        }
    }
    /// Inequality condition `self != other`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn ne(self, other: Self) -> Cond {
        Cond {
            inner: FactCondition {
                lhs: self.inner,
                op: FactComparison::Unequal,
                rhs: other.inner,
            },
        }
    }
    /// Strictly-less-than condition `self < other`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn lt(self, other: Self) -> Cond {
        Cond {
            inner: FactCondition {
                lhs: self.inner,
                op: FactComparison::Less,
                rhs: other.inner,
            },
        }
    }
    /// Less-than-or-equal condition `self <= other`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn le(self, other: Self) -> Cond {
        Cond {
            inner: FactCondition {
                lhs: self.inner,
                op: FactComparison::AtMost,
                rhs: other.inner,
            },
        }
    }
    /// Strictly-greater-than condition `self > other`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn gt(self, other: Self) -> Cond {
        Cond {
            inner: FactCondition {
                lhs: self.inner,
                op: FactComparison::Greater,
                rhs: other.inner,
            },
        }
    }
    /// Greater-than-or-equal condition `self >= other`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn ge(self, other: Self) -> Cond {
        Cond {
            inner: FactCondition {
                lhs: self.inner,
                op: FactComparison::AtLeast,
                rhs: other.inner,
            },
        }
    }
    /// Regex match condition on `self`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn matches(self, pattern: impl Into<TextInput>) -> Cond {
        Cond {
            inner: FactCondition {
                lhs: self.inner,
                op: FactComparison::Matches,
                rhs: FactExpr::Text(LiteralText::from(pattern.into().0)),
            },
        }
    }
    /// Regex exclusion condition on `self`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn excludes(self, pattern: impl Into<TextInput>) -> Cond {
        Cond {
            inner: FactCondition {
                lhs: self.inner,
                op: FactComparison::Excludes,
                rhs: FactExpr::Text(LiteralText::from(pattern.into().0)),
            },
        }
    }
    /// Membership condition `self in other`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn is_in(self, other: Self) -> Cond {
        Cond {
            inner: FactCondition {
                lhs: self.inner,
                op: FactComparison::In,
                rhs: other.inner,
            },
        }
    }
    /// Negated membership condition `self not in other`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn not_in(self, other: Self) -> Cond {
        Cond {
            inner: FactCondition {
                lhs: self.inner,
                op: FactComparison::NotIn,
                rhs: other.inner,
            },
        }
    }
    /// Prefix condition `self starts_with other`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn starts_with(self, other: Self) -> Cond {
        Cond {
            inner: FactCondition {
                lhs: self.inner,
                op: FactComparison::StartsWith,
                rhs: other.inner,
            },
        }
    }
    /// Negated prefix condition `self not starts_with other`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn not_starts_with(self, other: Self) -> Cond {
        Cond {
            inner: FactCondition {
                lhs: self.inner,
                op: FactComparison::NotStartsWith,
                rhs: other.inner,
            },
        }
    }
    /// Suffix condition `self ends_with other`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn ends_with(self, other: Self) -> Cond {
        Cond {
            inner: FactCondition {
                lhs: self.inner,
                op: FactComparison::EndsWith,
                rhs: other.inner,
            },
        }
    }
    /// Negated suffix condition `self not ends_with other`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn not_ends_with(self, other: Self) -> Cond {
        Cond {
            inner: FactCondition {
                lhs: self.inner,
                op: FactComparison::NotEndsWith,
                rhs: other.inner,
            },
        }
    }
    /// Glob match condition on `self`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn glob(self, pattern: impl Into<TextInput>) -> Cond {
        Cond {
            inner: FactCondition {
                lhs: self.inner,
                op: FactComparison::Glob,
                rhs: FactExpr::Text(LiteralText::from(pattern.into().0)),
            },
        }
    }
    /// Negated glob match condition on `self`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn not_glob(self, pattern: impl Into<TextInput>) -> Cond {
        Cond {
            inner: FactCondition {
                lhs: self.inner,
                op: FactComparison::NotGlob,
                rhs: FactExpr::Text(LiteralText::from(pattern.into().0)),
            },
        }
    }
}

impl Cond {
    /// Combine disjunctive conjunction branches into a [`CondGroup`].
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn any_of<B>(branches: impl IntoIterator<Item = B>) -> CondGroup
    where
        B: IntoIterator<Item = Self>,
    {
        CondGroup {
            inner: FactDisjunction {
                branches: branches
                    .into_iter()
                    .map(|branch| branch.into_iter().map(|cond| cond.inner).collect())
                    .collect(),
            },
        }
    }
}

impl CondGroup {
    /// Append another disjunctive conjunction branch to `self`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn or_branch(mut self, branch: impl IntoIterator<Item = Cond>) -> Self {
        self.inner
            .branches
            .push(branch.into_iter().map(|cond| cond.inner).collect());
        self
    }
}

impl NodeVar {
    /// Construct an unscoped `NodeVar` with `scope = 0` and `ordinal`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn of(ordinal: impl Into<CountInput>) -> Self {
        Self {
            kind: NodeVarKind::Scoped {
                scope: Count::ZERO,
                ordinal: Count(ordinal.into().0),
            },
        }
    }
    /// Construct a module-scoped `NodeVar` whose capture name never collides across modules.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub const fn scoped(scope: CountInput, ordinal: CountInput) -> Self {
        Self {
            kind: NodeVarKind::Scoped {
                scope: Count(scope.0),
                ordinal: Count(ordinal.0),
            },
        }
    }
    /// Root sentinel handle resolved to the selector's root node.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub const fn root() -> Self {
        Self {
            kind: NodeVarKind::Scoped {
                scope: Count::ZERO,
                ordinal: Count::ZERO,
            },
        }
    }
}

impl PropRef {
    /// Read any [`Property`] on captured node `var`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub const fn of(var: NodeVar, property: Property) -> Self {
        Self { var, property }
    }
    /// Read any provider `SyntaxFact` on captured node `var`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub const fn fact(var: NodeVar, property: SyntaxFact) -> Self {
        Self {
            var,
            property: Property::Fact(property),
        }
    }
    /// Read source text on captured node `var`.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub const fn text(var: NodeVar) -> Self {
        Self {
            var,
            property: Property::Text,
        }
    }
}

impl KeyPair {
    /// Construct one paired `(left, right)` equi-join key.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn of(left: impl Into<MatchKeySide>, right: impl Into<MatchKeySide>) -> Self {
        Self {
            left: left.into(),
            right: right.into(),
        }
    }
}

impl DistinctBy {
    /// Count all rows in each group.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub const fn all_rows() -> Self {
        Self::AllRows
    }
    /// Count distinct values of `key` per group.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn by(key: impl Into<MatchKeySide>) -> Self {
        Self::By(key.into())
    }
}

impl EmitValue {
    /// Project a scalar property from a captured selector node.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub const fn prop(prop: PropRef) -> Self {
        Self::Prop(prop)
    }
    /// Project a scalar [`Expr`] evaluated over selector captures.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub const fn expr(expr: Expr) -> Self {
        Self::Expr(expr)
    }
}

impl MatchKeySide {
    /// Key on an extracted AST/file/line property (`PropRef`).
    #[must_use = "use the returned expression, condition, or flow value"]
    pub const fn prop(prop: PropRef) -> Self {
        Self::Prop(prop)
    }
    /// Key on an arbitrary scalar [`Expr`].
    #[must_use = "use the returned expression, condition, or flow value"]
    pub const fn expr(expr: Expr) -> Self {
        Self::Expr(expr)
    }
}

impl MatchKey {
    /// Join both selectors' root nodes on the same [`Property`].
    #[must_use = "use the returned expression, condition, or flow value"]
    pub const fn same_prop(property: Property) -> Self {
        Self::SameRootProp(property)
    }
    /// Join a property from the left selector with a property from the right selector.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub const fn pair(left: PropRef, right: PropRef) -> Self {
        Self::Pair { left, right }
    }
    /// Join arbitrary sides across selector properties and scalar expressions.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn sides(left: impl Into<MatchKeySide>, right: impl Into<MatchKeySide>) -> Self {
        Self::Sides {
            left: left.into(),
            right: right.into(),
        }
    }
    /// Join on a non-empty conjunction of paired equi-join keys.
    #[must_use = "use the returned expression, condition, or flow value"]
    pub fn many(pairs: impl IntoIterator<Item = KeyPair>) -> Self {
        Self::Many(pairs.into_iter().collect())
    }
}
