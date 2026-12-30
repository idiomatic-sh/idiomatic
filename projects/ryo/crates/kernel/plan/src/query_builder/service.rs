//! Profiled facade implementing `QueryBuilderServicePort` and receiverless constructors for the 5-concept types.

use super::concepts::builder::interface::BuilderServicePort;
use super::errors::QueryBuildError;
use super::interface::QueryBuilderServicePort;
use super::types::{
    CaptureBinding, ColumnName, CompareBindingSpec, CompareClauseSpec, CompareDistinctSpec,
    CompareEmitAnchorSpec, ComparePredSpec, CompareValueExpr, ContextAxis, ContextEdge,
    ContextPath, DirectiveArg, EdgeSeal, ElementAnchor, EmitBound, ExtractCellExpr,
    ExtractColumnSpec, FactComparison, FactCondition, FactExpr, FactInlineTest, FactProperty,
    FactSeries, FileAnchor, FileFilter, FileFlagFilter, KindName, KindSelection, LineAnchor,
    LineScope, LiteralText, MatchQueryStage, MultiQuerySpec, NodeAnchor, OrderComparison,
    QueryCaptureName, QueryClause, QueryEdgeKeySpec, QueryFieldName, QueryInt, QueryRegex,
    QueryRelationName, QueryRepeatCount, QuerySpec, RegexPolarity, RuleArm, SetMembership, Shape,
    SuppressionPolicy, SuppressionScope, TokenAnchor, WrapperBranchSpec, WrapperFieldSpec,
};
use crate::compare_plan::types::{QueryPlan, RelationSchema};
use crate::pattern_plan::types::MatchPlan;
use instrumentation::{Instruments, PointName};
use ryo_relations::description::types::{KindVocabulary, ProviderCapabilities, SyntaxProperty};
use ryo_relations::table::types::Count;

/// Profiled facade implementing `QueryBuilderServicePort`.
pub(super) struct QueryBuilderService<B, I> {
    /// Internal lowering and verification core.
    core: B,
    /// Exclusive measurement kit injected at construction.
    instruments: I,
}

impl<B, I> QueryBuilderService<B, I>
where
    B: BuilderServicePort,
    I: Instruments,
{
    /// Bind the internal builder core and measurement kit.
    pub(super) const fn new(core: B, instruments: I) -> Self {
        Self { core, instruments }
    }
}

impl<B, I> QueryBuilderServicePort for QueryBuilderService<B, I>
where
    B: BuilderServicePort,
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
                self.core
                    .build_match(spec, vocabulary, node_count, capabilities)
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
                self.core
                    .build_query(spec, vocabulary, node_count, hosted_schemas, capabilities)
            })
    }
}

impl FileFilter {
    /// Start an unfiltered Stage-0 file filter matching all files.
    #[must_use = "populate predicates or assign the FileFilter to QueryClause::files"]
    pub const fn any() -> Self {
        Self {
            path_globs: Vec::new(),
            exclude_path_globs: Vec::new(),
            path_matches: Vec::new(),
            path_excludes: Vec::new(),
            path_prefixes: Vec::new(),
            path_suffixes: Vec::new(),
            executable: FileFlagFilter::Any,
            readable: FileFlagFilter::Any,
            module_globs: Vec::new(),
        }
    }
}

impl NodeAnchor {
    /// Anchor a single concrete AST node kind.
    #[must_use = "use the NodeAnchor in a QueryClause or ContextEdge"]
    pub fn kind(name: impl Into<KindName>) -> Self {
        Self {
            node_kinds: KindSelection::Only(vec![name.into()]),
            node_tests: Vec::new(),
            node_edges: Vec::new(),
            node_bind: CaptureBinding::Anonymous,
        }
    }

    /// Anchor any of the listed concrete AST node kinds.
    #[must_use = "use the NodeAnchor in a QueryClause or ContextEdge"]
    pub fn kinds<I, K>(names: I) -> Self
    where
        I: IntoIterator<Item = K>,
        K: Into<KindName>,
    {
        Self {
            node_kinds: KindSelection::Only(names.into_iter().map(Into::into).collect()),
            node_tests: Vec::new(),
            node_edges: Vec::new(),
            node_bind: CaptureBinding::Anonymous,
        }
    }

    /// Anchor any AST node kind except the listed kinds.
    #[must_use = "use the NodeAnchor in a QueryClause or ContextEdge"]
    pub fn except<I, K>(excluded: I) -> Self
    where
        I: IntoIterator<Item = K>,
        K: Into<KindName>,
    {
        Self {
            node_kinds: KindSelection::Except(excluded.into_iter().map(Into::into).collect()),
            node_tests: Vec::new(),
            node_edges: Vec::new(),
            node_bind: CaptureBinding::Anonymous,
        }
    }

    /// Anchor any AST node kind (valid on nested edges; forbidden on root).
    #[must_use = "use the NodeAnchor in a ContextEdge"]
    pub const fn any() -> Self {
        Self {
            node_kinds: KindSelection::Any,
            node_tests: Vec::new(),
            node_edges: Vec::new(),
            node_bind: CaptureBinding::Anonymous,
        }
    }
}

impl ElementAnchor {
    /// Anchor a single concrete node or token kind.
    #[must_use = "use the ElementAnchor in a QueryClause or ContextEdge"]
    pub fn kind(name: impl Into<KindName>) -> Self {
        Self {
            element_kinds: KindSelection::Only(vec![name.into()]),
            element_tests: Vec::new(),
            element_edges: Vec::new(),
            element_bind: CaptureBinding::Anonymous,
        }
    }

    /// Anchor any of the listed node or token kinds.
    #[must_use = "use the ElementAnchor in a QueryClause or ContextEdge"]
    pub fn kinds<I, K>(names: I) -> Self
    where
        I: IntoIterator<Item = K>,
        K: Into<KindName>,
    {
        Self {
            element_kinds: KindSelection::Only(names.into_iter().map(Into::into).collect()),
            element_tests: Vec::new(),
            element_edges: Vec::new(),
            element_bind: CaptureBinding::Anonymous,
        }
    }

    /// Anchor any node or token kind (valid on nested edges; forbidden on root).
    #[must_use = "use the ElementAnchor in a ContextEdge"]
    pub const fn any() -> Self {
        Self {
            element_kinds: KindSelection::Any,
            element_tests: Vec::new(),
            element_edges: Vec::new(),
            element_bind: CaptureBinding::Anonymous,
        }
    }
}

impl TokenAnchor {
    /// Anchor a single concrete lexical token kind.
    #[must_use = "use the TokenAnchor in a QueryClause or ContextEdge"]
    pub fn kind(name: impl Into<KindName>) -> Self {
        Self {
            token_kinds: KindSelection::Only(vec![name.into()]),
            token_tests: Vec::new(),
            token_edges: Vec::new(),
            token_bind: CaptureBinding::Anonymous,
        }
    }

    /// Anchor any of the listed lexical token kinds.
    #[must_use = "use the TokenAnchor in a QueryClause or ContextEdge"]
    pub fn kinds<I, K>(names: I) -> Self
    where
        I: IntoIterator<Item = K>,
        K: Into<KindName>,
    {
        Self {
            token_kinds: KindSelection::Only(names.into_iter().map(Into::into).collect()),
            token_tests: Vec::new(),
            token_edges: Vec::new(),
            token_bind: CaptureBinding::Anonymous,
        }
    }

    /// Anchor any lexical token kind (requires a physical discriminator when used as root).
    #[must_use = "attach a lexical discriminator or use the TokenAnchor in a ContextEdge"]
    pub const fn any() -> Self {
        Self {
            token_kinds: KindSelection::Any,
            token_tests: Vec::new(),
            token_edges: Vec::new(),
            token_bind: CaptureBinding::Anonymous,
        }
    }
}

impl LineAnchor {
    /// Anchor any source line (requires a physical discriminator on root or neighbor line).
    #[must_use = "attach a lexical discriminator or neighbor before building a QueryClause"]
    pub const fn any() -> Self {
        Self {
            scope: LineScope::Any,
            tests: Vec::new(),
            edges: Vec::new(),
            bind: CaptureBinding::Anonymous,
        }
    }
}

impl FileAnchor {
    /// Anchor the whole file.
    #[must_use = "use the FileAnchor in a QueryClause"]
    pub const fn whole() -> Self {
        Self {
            tests: Vec::new(),
            edges: Vec::new(),
            bind: CaptureBinding::Anonymous,
        }
    }
}

impl ContextEdge {
    /// Construct an existential direct edge along `axis` to `target`.
    #[must_use = "attach the ContextEdge to an anchor's edges list"]
    pub fn direct(axis: ContextAxis, target: impl Into<Shape>) -> Self {
        Self {
            axis,
            path: ContextPath::Direct,
            seal: EdgeSeal::Exists,
            key: QueryEdgeKeySpec::Auto,
            target: target.into(),
        }
    }
}

impl WrapperBranchSpec {
    /// Construct a wrapper branch following `field` of `kind`.
    #[must_use = "pass the WrapperBranchSpec inside ContextPath::ThroughAny"]
    pub fn field(kind: impl Into<KindName>, field: impl Into<QueryFieldName>) -> Self {
        Self {
            wrapper_kind: kind.into(),
            wrapper_field: WrapperFieldSpec::Field(field.into()),
            wrapper_tests: Vec::new(),
        }
    }

    /// Construct a wrapper branch following any direct child of `kind`.
    #[must_use = "pass the WrapperBranchSpec inside ContextPath::ThroughAny"]
    pub fn any_child(kind: impl Into<KindName>) -> Self {
        Self {
            wrapper_kind: kind.into(),
            wrapper_field: WrapperFieldSpec::Any,
            wrapper_tests: Vec::new(),
        }
    }
}

impl FactInlineTest {
    /// Inline text-domain syntax-property comparison.
    #[must_use = "attach the FactInlineTest to an anchor via NodeTest::Fact or LexicalTest::Fact"]
    pub fn text(
        property: SyntaxProperty,
        comparison: OrderComparison,
        value: impl Into<LiteralText>,
    ) -> Self {
        Self::Text {
            property,
            comparison,
            value: value.into(),
        }
    }

    /// Inline text-domain syntax-property set membership check.
    #[must_use = "attach the FactInlineTest to an anchor via NodeTest::Fact or LexicalTest::Fact"]
    pub fn text_set<I, T>(property: SyntaxProperty, membership: SetMembership, values: I) -> Self
    where
        I: IntoIterator<Item = T>,
        T: Into<LiteralText>,
    {
        Self::TextSet {
            property,
            membership,
            values: values.into_iter().map(Into::into).collect(),
        }
    }

    /// Inline numeric syntax-property comparison.
    #[must_use = "attach the FactInlineTest to an anchor via NodeTest::Fact or LexicalTest::Fact"]
    pub fn number(
        property: SyntaxProperty,
        comparison: OrderComparison,
        value: impl Into<QueryInt>,
    ) -> Self {
        Self::Number {
            property,
            comparison,
            value: value.into(),
        }
    }

    /// Inline regex predicate on an eligible bounded leaf string syntax property.
    #[must_use = "attach the FactInlineTest to an anchor via NodeTest::Fact or LexicalTest::Fact"]
    pub fn pattern(
        property: SyntaxProperty,
        polarity: RegexPolarity,
        pattern: impl Into<QueryRegex>,
    ) -> Self {
        Self::Pattern {
            property,
            polarity,
            pattern: pattern.into(),
        }
    }
}

impl FactExpr {
    /// Read a provider `SyntaxProperty` on `capture`.
    #[must_use = "use the FactExpr inside a FactCondition or ExtractColumnSpec"]
    pub fn fact(capture: impl Into<QueryCaptureName>, property: SyntaxProperty) -> Self {
        Self::Read(capture.into(), FactProperty::Fact(property))
    }

    /// Read any `FactProperty` on `capture`.
    #[must_use = "use the FactExpr inside a FactCondition or ExtractColumnSpec"]
    pub fn read(capture: impl Into<QueryCaptureName>, property: FactProperty) -> Self {
        Self::Read(capture.into(), property)
    }

    /// Read exact source text of `capture`.
    #[must_use = "use the FactExpr inside a FactCondition or ExtractColumnSpec"]
    pub fn text_of(capture: impl Into<QueryCaptureName>) -> Self {
        Self::Read(capture.into(), FactProperty::Text)
    }

    /// Constant UTF-8 literal text.
    #[must_use = "use the FactExpr inside a FactCondition or ExtractColumnSpec"]
    pub fn literal(value: impl Into<LiteralText>) -> Self {
        Self::Text(value.into())
    }

    /// Constant signed integer.
    #[must_use = "use the FactExpr inside a FactCondition or ExtractColumnSpec"]
    pub fn int(value: impl Into<QueryInt>) -> Self {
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
    #[must_use = "attach the FactCondition to QueryClause::conditions"]
    pub const fn comparing(lhs: FactExpr, op: FactComparison, rhs: FactExpr) -> Self {
        Self { lhs, op, rhs }
    }

    /// Construct an equality condition (`lhs = rhs`).
    #[must_use = "attach the FactCondition to QueryClause::conditions"]
    pub const fn eq(lhs: FactExpr, rhs: FactExpr) -> Self {
        Self::comparing(lhs, FactComparison::Equal, rhs)
    }

    /// Construct an inequality condition (`lhs != rhs`).
    #[must_use = "attach the FactCondition to QueryClause::conditions"]
    pub const fn ne(lhs: FactExpr, rhs: FactExpr) -> Self {
        Self::comparing(lhs, FactComparison::Unequal, rhs)
    }

    /// Construct a strictly-less-than condition (`lhs < rhs`).
    #[must_use = "attach the FactCondition to QueryClause::conditions"]
    pub const fn lt(lhs: FactExpr, rhs: FactExpr) -> Self {
        Self::comparing(lhs, FactComparison::Less, rhs)
    }

    /// Construct a strictly-greater-than condition (`lhs > rhs`).
    #[must_use = "attach the FactCondition to QueryClause::conditions"]
    pub const fn gt(lhs: FactExpr, rhs: FactExpr) -> Self {
        Self::comparing(lhs, FactComparison::Greater, rhs)
    }
}

impl QueryClause {
    /// Start a Stage-1 clause anchored on `root`.
    #[must_use = "embed the QueryClause inside a RuleArm or ExtractClauseSpec"]
    pub fn matching(root: impl Into<Shape>) -> Self {
        Self {
            root: root.into(),
            files: FileFilter::any(),
            conditions: Vec::new(),
            or_groups: Vec::new(),
        }
    }
}

impl QuerySpec {
    /// Construct a single-arm `QuerySpec`.
    #[must_use = "pass the QuerySpec to QueryBuilderServicePort::build_match or MatchQueryStage::Present"]
    pub fn of(first_arm: RuleArm) -> Self {
        Self {
            arms: vec![first_arm],
        }
    }
}

impl SuppressionPolicy {
    /// Construct a scoped language attribute suppression policy.
    #[must_use = "assign the SuppressionPolicy on RuleArm::Emit or ExtractClauseSpec"]
    pub fn scoped(argument: impl Into<DirectiveArg>, scope: SuppressionScope) -> Self {
        Self::Scoped {
            argument: argument.into(),
            scope,
        }
    }

    /// Construct a comment directive suppression policy.
    #[must_use = "assign the SuppressionPolicy on RuleArm::Emit or ExtractClauseSpec"]
    pub fn comments<I, R>(
        rules: I,
        directive: impl Into<QueryRegex>,
        entry: impl Into<QueryRegex>,
    ) -> Self
    where
        I: IntoIterator<Item = R>,
        R: Into<LiteralText>,
    {
        Self::Comments {
            rules: rules.into_iter().map(Into::into).collect(),
            directive: directive.into(),
            entry: entry.into(),
        }
    }

    /// Construct a comment directive audit policy.
    #[must_use = "assign the SuppressionPolicy on RuleArm::Emit or ExtractClauseSpec"]
    pub fn audit_comments<I, R>(
        rules: I,
        directive: impl Into<QueryRegex>,
        entry: impl Into<QueryRegex>,
    ) -> Self
    where
        I: IntoIterator<Item = R>,
        R: Into<LiteralText>,
    {
        Self::AuditComments {
            rules: rules.into_iter().map(Into::into).collect(),
            directive: directive.into(),
            entry: entry.into(),
        }
    }
}

impl ExtractColumnSpec {
    /// Project a scalar `FactExpr` into `name`.
    #[must_use = "include the ExtractColumnSpec in ExtractClauseSpec::columns"]
    pub fn scalar(name: impl Into<ColumnName>, expr: FactExpr) -> Self {
        Self {
            name: name.into(),
            expr: ExtractCellExpr::Scalar(expr),
        }
    }

    /// Project one capture's file-qualified span into `name`.
    #[must_use = "include the ExtractColumnSpec in ExtractClauseSpec::columns"]
    pub fn span(name: impl Into<ColumnName>, capture: impl Into<QueryCaptureName>) -> Self {
        Self {
            name: name.into(),
            expr: ExtractCellExpr::SlotSpan(capture.into()),
        }
    }

    /// Project the inclusive hull span across two captures into `name`.
    #[must_use = "include the ExtractColumnSpec in ExtractClauseSpec::columns"]
    pub fn hull_span(
        name: impl Into<ColumnName>,
        start: impl Into<QueryCaptureName>,
        end: impl Into<QueryCaptureName>,
    ) -> Self {
        Self {
            name: name.into(),
            expr: ExtractCellExpr::HullSpan(start.into(), end.into()),
        }
    }
}

impl CompareBindingSpec {
    /// Bind `alias` to rows of `relation`.
    #[must_use = "pass the CompareBindingSpec to CompareClauseSpec::clause or a correlated subquery"]
    pub fn bind(
        alias: impl Into<QueryCaptureName>,
        relation: impl Into<QueryRelationName>,
    ) -> Self {
        Self {
            alias: alias.into(),
            relation: relation.into(),
        }
    }
}

impl CompareValueExpr {
    /// Read `column` from bound relation `alias`.
    #[must_use = "use the CompareValueExpr in a ComparePredSpec or CompareEmitFieldSpec"]
    pub fn col(alias: impl Into<QueryCaptureName>, column: impl Into<ColumnName>) -> Self {
        Self::Column {
            alias: alias.into(),
            column: column.into(),
        }
    }

    /// Constant UTF-8 text value.
    #[must_use = "use the CompareValueExpr in a ComparePredSpec or CompareEmitFieldSpec"]
    pub fn text(value: impl Into<LiteralText>) -> Self {
        Self::Text(value.into())
    }

    /// Constant signed integer value.
    #[must_use = "use the CompareValueExpr in a ComparePredSpec or CompareEmitFieldSpec"]
    pub fn int(value: impl Into<QueryInt>) -> Self {
        Self::Number(value.into())
    }
}

impl ComparePredSpec {
    /// Logical conjunction (`left and right`).
    #[must_use = "pass the combined ComparePredSpec into CompareClauseSpec::clause or another predicate"]
    pub fn conjunction(left: Self, right: Self) -> Self {
        Self::And(Box::new(left), Box::new(right))
    }

    /// Logical disjunction (`left or right`).
    #[must_use = "pass the combined ComparePredSpec into CompareClauseSpec::clause or another predicate"]
    pub fn disjunction(left: Self, right: Self) -> Self {
        Self::Or(Box::new(left), Box::new(right))
    }

    /// Scalar equality comparison (`left = right`).
    #[must_use = "pass the ComparePredSpec into CompareClauseSpec::clause or a combinator"]
    pub const fn eq(left: CompareValueExpr, right: CompareValueExpr) -> Self {
        Self::Compare {
            left,
            comparison: FactComparison::Equal,
            right,
        }
    }

    /// Correlated antijoin (`not exists`).
    #[must_use = "pass the ComparePredSpec into CompareClauseSpec::clause or a combinator"]
    pub fn not_exists(binding: CompareBindingSpec, predicate: Self) -> Self {
        Self::NotExists {
            binding,
            predicate: Box::new(predicate),
        }
    }

    /// Correlated semijoin (`exists`).
    #[must_use = "pass the ComparePredSpec into CompareClauseSpec::clause or a combinator"]
    pub fn exists(binding: CompareBindingSpec, predicate: Self) -> Self {
        Self::Exists {
            binding,
            predicate: Box::new(predicate),
        }
    }

    /// Correlated count predicate.
    #[must_use = "pass the ComparePredSpec into CompareClauseSpec::clause or a combinator"]
    pub fn count(
        binding: CompareBindingSpec,
        distinct: CompareDistinctSpec,
        predicate: Self,
        comparison: OrderComparison,
        rhs: CompareValueExpr,
    ) -> Self {
        Self::Count {
            binding,
            distinct,
            predicate: Box::new(predicate),
            comparison,
            rhs,
        }
    }
}

impl CompareClauseSpec {
    /// Start a Stage-2 comparison clause emitting findings anchored at `(anchor_alias, anchor_col)`.
    #[must_use = "include the CompareClauseSpec in MultiQuerySpec::compares"]
    pub fn clause(
        bindings: Vec<CompareBindingSpec>,
        predicate: ComparePredSpec,
        anchor_alias: impl Into<QueryCaptureName>,
        anchor_column: impl Into<ColumnName>,
    ) -> Self {
        Self {
            compare_bindings: bindings,
            compare_predicate: predicate,
            compare_anchor: CompareEmitAnchorSpec {
                alias: anchor_alias.into(),
                column: anchor_column.into(),
            },
            compare_fields: Vec::new(),
        }
    }
}

impl MultiQuerySpec {
    /// Start an empty 2-stage query specification.
    #[must_use = "populate stages on MultiQuerySpec and pass it to QueryBuilderServicePort::build_query"]
    pub const fn empty() -> Self {
        Self {
            match_query: MatchQueryStage::Absent,
            extracts: Vec::new(),
            compares: Vec::new(),
        }
    }
}

impl EmitBound {
    /// Byte start offset of `capture`.
    #[must_use = "pass the EmitBound into EmitExtent::Bounds"]
    pub fn start(capture: impl Into<QueryCaptureName>) -> Self {
        Self::Start(capture.into())
    }

    /// Exclusive byte end offset of `capture`.
    #[must_use = "pass the EmitBound into EmitExtent::Bounds"]
    pub fn end(capture: impl Into<QueryCaptureName>) -> Self {
        Self::End(capture.into())
    }
}

impl QueryRepeatCount {
    /// Zero repetitions.
    pub const ZERO: Self = Self(0_usize);
}
