//! Profiled facade implementing `QueryBuilderServicePort` and receiverless constructors for the 5-concept types.

use super::concepts::builder::interface::BuilderServicePort;
use super::errors::{QueryBuildError, QueryPackBuildError};
use super::interface::QueryBuilderServicePort;
use super::schema::{
    AutoAnchor, CaptureBinding, CompareBindingSpec, CompareClauseSpec, CompareDistinctSpec,
    CompareEmitAnchorSpec, ComparePredSpec, CompareValueExpr, CompareWitnessSpec, ContextEdge,
    ExtractCellExpr, ExtractColumnSpec, FileAnchor, LineAnchor, MatchQueryStage, MultiQuerySpec,
    QueryClause, QueryEdgeKeySpec, QuerySpec, RuleArm, Shape,
};
use super::schema::{ColumnName, QueryRelationName};
use super::types::{
    AstFieldName, CaptureName, DirectiveArg, EmitBound, FactInlineTest, FileFilter, FileFlagFilter,
    IntLiteral, KindName, LineScope, LiteralText, OrderComparison, RegexPattern, RegexPolarity,
    RepeatCount, SelectorLanguage, SetMembership, SuppressionPolicy, SuppressionScope,
};
use super::types::{
    BranchCount, ContextAxis, ContextPath, FactComparison, FactExpr, KindSelection, LexicalTest,
    NodeTest,
};
use super::types::{WrapperBranch, WrapperField};
use crate::compare_plan::types::{QueryPlan, QueryPlans, RelationSchema};
use crate::pattern_plan::types::{MatchPlan, MatchPlans};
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

    fn build_match_pack(
        &self,
        specs: &[QuerySpec],
        vocabulary: &KindVocabulary,
        node_count: Count,
        capabilities: ProviderCapabilities,
    ) -> Result<MatchPlans, QueryPackBuildError> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                self.core
                    .build_match_pack(specs, vocabulary, node_count, capabilities)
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
                self.core.build_query_pack(
                    specs,
                    vocabulary,
                    node_count,
                    hosted_schemas,
                    capabilities,
                )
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

impl AutoAnchor {
    /// Anchor a single concrete syntax kind, inferring `Node` vs `Token` from `KindVocabulary`.
    #[must_use = "use the AutoAnchor in a QueryClause or ContextEdge"]
    pub fn kind(name: impl Into<KindName>) -> Self {
        Self {
            auto_kinds: KindSelection::Only(vec![name.into()]),
            auto_tests: Vec::new(),
            auto_edges: Vec::new(),
            auto_bind: CaptureBinding::Anonymous,
        }
    }

    /// Anchor any of the listed syntax kinds, inferring `Node`, `Token`, or `Element` from `KindVocabulary`.
    #[must_use = "use the AutoAnchor in a QueryClause or ContextEdge"]
    pub fn kinds<I, K>(names: I) -> Self
    where
        I: IntoIterator<Item = K>,
        K: Into<KindName>,
    {
        Self {
            auto_kinds: KindSelection::Only(names.into_iter().map(Into::into).collect()),
            auto_tests: Vec::new(),
            auto_edges: Vec::new(),
            auto_bind: CaptureBinding::Anonymous,
        }
    }

    /// Anchor any syntax kind in the inferred class except the listed kinds.
    #[must_use = "use the AutoAnchor in a QueryClause or ContextEdge"]
    pub fn except<I, K>(excluded: I) -> Self
    where
        I: IntoIterator<Item = K>,
        K: Into<KindName>,
    {
        Self {
            auto_kinds: KindSelection::Except(excluded.into_iter().map(Into::into).collect()),
            auto_tests: Vec::new(),
            auto_edges: Vec::new(),
            auto_bind: CaptureBinding::Anonymous,
        }
    }

    /// Anchor any node or token kind (valid on nested edges; forbidden on root).
    #[must_use = "use the AutoAnchor in a ContextEdge"]
    pub const fn any() -> Self {
        Self {
            auto_kinds: KindSelection::Any,
            auto_tests: Vec::new(),
            auto_edges: Vec::new(),
            auto_bind: CaptureBinding::Anonymous,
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
            seal: BranchCount::Exists,
            key: QueryEdgeKeySpec::Auto,
            target: target.into(),
        }
    }
}

impl WrapperBranch {
    /// Construct a wrapper branch following `field` of `kind`.
    #[must_use = "pass the WrapperBranch inside ContextPath::ThroughAny"]
    pub fn field(kind: impl Into<KindName>, field: impl Into<AstFieldName>) -> Self {
        Self {
            wrapper_kind: kind.into(),
            wrapper_field: WrapperField::Field(field.into()),
            wrapper_tests: Vec::new(),
        }
    }

    /// Construct a wrapper branch following any direct child of `kind`.
    #[must_use = "pass the WrapperBranch inside ContextPath::ThroughAny"]
    pub fn any_child(kind: impl Into<KindName>) -> Self {
        Self {
            wrapper_kind: kind.into(),
            wrapper_field: WrapperField::Any,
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
        value: impl Into<IntLiteral>,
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
        pattern: impl Into<RegexPattern>,
    ) -> Self {
        Self::Pattern {
            property,
            polarity,
            pattern: pattern.into(),
        }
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
            language: SelectorLanguage::Default,
        }
    }
}

impl From<QuerySpec> for MultiQuerySpec {
    fn from(spec: QuerySpec) -> Self {
        Self {
            match_query: MatchQueryStage::Present(spec),
            extracts: Vec::new(),
            compares: Vec::new(),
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
        directive: impl Into<RegexPattern>,
        entry: impl Into<RegexPattern>,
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
        directive: impl Into<RegexPattern>,
        entry: impl Into<RegexPattern>,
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
    pub fn span(name: impl Into<ColumnName>, capture: impl Into<CaptureName>) -> Self {
        Self {
            name: name.into(),
            expr: ExtractCellExpr::SlotSpan(capture.into()),
        }
    }

    /// Project the inclusive hull span across two captures into `name`.
    #[must_use = "include the ExtractColumnSpec in ExtractClauseSpec::columns"]
    pub fn hull_span(
        name: impl Into<ColumnName>,
        start: impl Into<CaptureName>,
        end: impl Into<CaptureName>,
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
    pub fn bind(alias: impl Into<CaptureName>, relation: impl Into<QueryRelationName>) -> Self {
        Self {
            alias: alias.into(),
            relation: relation.into(),
        }
    }
}

impl CompareValueExpr {
    /// Read `column` from bound relation `alias`.
    #[must_use = "use the CompareValueExpr in a ComparePredSpec or CompareEmitFieldSpec"]
    pub fn col(alias: impl Into<CaptureName>, column: impl Into<ColumnName>) -> Self {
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
    pub fn int(value: impl Into<IntLiteral>) -> Self {
        Self::Number(value.into())
    }
}

impl ComparePredSpec {
    /// Logical conjunction (`self and right`).
    #[must_use = "pass the combined ComparePredSpec into CompareClauseSpec::clause or another predicate"]
    pub fn conjunction(self, right: Self) -> Self {
        Self::And(Box::new(self), Box::new(right))
    }

    /// Logical disjunction (`self or right`).
    #[must_use = "pass the combined ComparePredSpec into CompareClauseSpec::clause or another predicate"]
    pub fn disjunction(self, right: Self) -> Self {
        Self::Or(Box::new(self), Box::new(right))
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
        anchor_alias: impl Into<CaptureName>,
        anchor_column: impl Into<ColumnName>,
    ) -> Self {
        Self {
            compare_bindings: bindings,
            compare_predicate: predicate,
            compare_anchor: CompareEmitAnchorSpec {
                alias: anchor_alias.into(),
                column: anchor_column.into(),
            },
            compare_witness: CompareWitnessSpec::Absent,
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
    pub fn start(capture: impl Into<CaptureName>) -> Self {
        Self::Start(capture.into())
    }

    /// Exclusive byte end offset of `capture`.
    #[must_use = "pass the EmitBound into EmitExtent::Bounds"]
    pub fn end(capture: impl Into<CaptureName>) -> Self {
        Self::End(capture.into())
    }
}

impl RepeatCount {
    /// Zero repetitions.
    pub const ZERO: Self = Self(0_usize);
}

impl From<AutoAnchor> for Shape {
    fn from(anchor: AutoAnchor) -> Self {
        Self::Auto(Box::new(anchor))
    }
}

impl From<LineAnchor> for Shape {
    fn from(anchor: LineAnchor) -> Self {
        Self::Line(Box::new(anchor))
    }
}

impl From<FileAnchor> for Shape {
    fn from(anchor: FileAnchor) -> Self {
        Self::File(Box::new(anchor))
    }
}

impl From<LexicalTest> for NodeTest {
    fn from(test: LexicalTest) -> Self {
        match test {
            LexicalTest::Text(lit) => Self::Text(lit),
            LexicalTest::TextIn(lits) => Self::TextIn(lits),
            LexicalTest::TextNotIn(lits) => Self::TextNotIn(lits),
            LexicalTest::StartsWith(lit) => Self::StartsWith(lit),
            LexicalTest::NotStartsWith(lit) => Self::NotStartsWith(lit),
            LexicalTest::EndsWith(lit) => Self::EndsWith(lit),
            LexicalTest::NotEndsWith(lit) => Self::NotEndsWith(lit),
            LexicalTest::Line(line) => Self::Line(line),
            LexicalTest::LineHead => Self::LineHead,
            LexicalTest::Matches(pat) => Self::Matches(pat),
            LexicalTest::Excludes(pat) => Self::Excludes(pat),
            LexicalTest::Capture(pat) => Self::Capture(pat),
            LexicalTest::Fact(fact) => Self::Fact(fact),
            LexicalTest::Join {
                other,
                other_prop,
                self_prop,
                comparison,
            } => Self::Join {
                other,
                other_prop,
                self_prop,
                comparison,
            },
        }
    }
}
