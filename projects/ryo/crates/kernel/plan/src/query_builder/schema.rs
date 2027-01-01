//! Internal compiler IR query specs, anchors, and standard value conversions for `query_builder`.

use super::types::{
    AstFieldName, BranchCount, CaptureName, ContextAxis, ContextPath, DirectiveArg, EmitBound,
    FactComparison, FactCondition, FactDisjunction, FactExpr, FactProperty, FileFilter, FileTest,
    GlobPattern, IntLiteral, KindName, KindSelection, LexicalTest, LineNumber, LineScope,
    LiteralText, NodeTest, OperatorName, OrderComparison, RegexPattern, RepeatCount,
    SelectorLanguage, SuppressionPolicy,
};

/// Internal owned text storage for query-builder identifiers and literals.
type TextStorage = Box<str>;

/// Named Stage-1 extracted or hosted relation.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QueryRelationName(pub(crate) TextStorage);

/// Named column inside a Stage-1 extracted or Stage-2 compared relation.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ColumnName(pub(crate) TextStorage);

/// Neighbor axis legal from one `LineAnchor` to an adjacent `LineAnchor`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LineEdgeAxis {
    /// Immediately preceding line.
    Prev,
    /// Immediately following line.
    Next,
}

impl From<&str> for KindName {
    fn from(value: &str) -> Self {
        Self(Box::from(value))
    }
}
impl From<String> for KindName {
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}
impl From<TextStorage> for KindName {
    fn from(value: TextStorage) -> Self {
        Self(value)
    }
}
impl From<&Self> for KindName {
    fn from(value: &Self) -> Self {
        value.clone()
    }
}
impl AsRef<str> for KindName {
    fn as_ref(&self) -> &str {
        self.0.as_ref()
    }
}

impl From<&str> for AstFieldName {
    fn from(value: &str) -> Self {
        Self(Box::from(value))
    }
}
impl From<String> for AstFieldName {
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}
impl From<TextStorage> for AstFieldName {
    fn from(value: TextStorage) -> Self {
        Self(value)
    }
}
impl From<&Self> for AstFieldName {
    fn from(value: &Self) -> Self {
        value.clone()
    }
}
impl AsRef<str> for AstFieldName {
    fn as_ref(&self) -> &str {
        self.0.as_ref()
    }
}

impl From<&str> for OperatorName {
    fn from(value: &str) -> Self {
        Self(Box::from(value))
    }
}
impl From<String> for OperatorName {
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}
impl From<TextStorage> for OperatorName {
    fn from(value: TextStorage) -> Self {
        Self(value)
    }
}
impl From<&Self> for OperatorName {
    fn from(value: &Self) -> Self {
        value.clone()
    }
}
impl AsRef<str> for OperatorName {
    fn as_ref(&self) -> &str {
        self.0.as_ref()
    }
}

impl From<&str> for LiteralText {
    fn from(value: &str) -> Self {
        Self(Box::from(value))
    }
}
impl From<String> for LiteralText {
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}
impl From<TextStorage> for LiteralText {
    fn from(value: TextStorage) -> Self {
        Self(value)
    }
}
impl From<&Self> for LiteralText {
    fn from(value: &Self) -> Self {
        value.clone()
    }
}
impl AsRef<str> for LiteralText {
    fn as_ref(&self) -> &str {
        self.0.as_ref()
    }
}

impl From<&str> for RegexPattern {
    fn from(value: &str) -> Self {
        Self(Box::from(value))
    }
}
impl From<String> for RegexPattern {
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}
impl From<TextStorage> for RegexPattern {
    fn from(value: TextStorage) -> Self {
        Self(value)
    }
}
impl From<&Self> for RegexPattern {
    fn from(value: &Self) -> Self {
        value.clone()
    }
}
impl AsRef<str> for RegexPattern {
    fn as_ref(&self) -> &str {
        self.0.as_ref()
    }
}

impl From<&str> for GlobPattern {
    fn from(value: &str) -> Self {
        Self(Box::from(value))
    }
}
impl From<String> for GlobPattern {
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}
impl From<TextStorage> for GlobPattern {
    fn from(value: TextStorage) -> Self {
        Self(value)
    }
}
impl From<&Self> for GlobPattern {
    fn from(value: &Self) -> Self {
        value.clone()
    }
}
impl AsRef<str> for GlobPattern {
    fn as_ref(&self) -> &str {
        self.0.as_ref()
    }
}

impl From<&str> for CaptureName {
    fn from(value: &str) -> Self {
        Self(Box::from(value))
    }
}
impl From<String> for CaptureName {
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}
impl From<TextStorage> for CaptureName {
    fn from(value: TextStorage) -> Self {
        Self(value)
    }
}
impl From<&Self> for CaptureName {
    fn from(value: &Self) -> Self {
        value.clone()
    }
}
impl AsRef<str> for CaptureName {
    fn as_ref(&self) -> &str {
        self.0.as_ref()
    }
}

impl From<&str> for QueryRelationName {
    fn from(value: &str) -> Self {
        Self(Box::from(value))
    }
}
impl From<String> for QueryRelationName {
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}
impl From<TextStorage> for QueryRelationName {
    fn from(value: TextStorage) -> Self {
        Self(value)
    }
}
impl From<&Self> for QueryRelationName {
    fn from(value: &Self) -> Self {
        value.clone()
    }
}
impl AsRef<str> for QueryRelationName {
    fn as_ref(&self) -> &str {
        self.0.as_ref()
    }
}

impl From<&str> for ColumnName {
    fn from(value: &str) -> Self {
        Self(Box::from(value))
    }
}
impl From<String> for ColumnName {
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}
impl From<TextStorage> for ColumnName {
    fn from(value: TextStorage) -> Self {
        Self(value)
    }
}
impl From<&Self> for ColumnName {
    fn from(value: &Self) -> Self {
        value.clone()
    }
}
impl AsRef<str> for ColumnName {
    fn as_ref(&self) -> &str {
        self.0.as_ref()
    }
}

impl From<&str> for DirectiveArg {
    fn from(value: &str) -> Self {
        Self(Box::from(value))
    }
}
impl From<String> for DirectiveArg {
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}
impl From<TextStorage> for DirectiveArg {
    fn from(value: TextStorage) -> Self {
        Self(value)
    }
}
impl From<&Self> for DirectiveArg {
    fn from(value: &Self) -> Self {
        value.clone()
    }
}
impl AsRef<str> for DirectiveArg {
    fn as_ref(&self) -> &str {
        self.0.as_ref()
    }
}

impl From<usize> for LineNumber {
    fn from(value: usize) -> Self {
        Self(value)
    }
}

impl From<LineNumber> for usize {
    fn from(value: LineNumber) -> Self {
        value.0
    }
}

impl From<usize> for RepeatCount {
    fn from(value: usize) -> Self {
        Self(value)
    }
}

impl From<RepeatCount> for usize {
    fn from(value: RepeatCount) -> Self {
        value.0
    }
}

impl From<i64> for IntLiteral {
    fn from(value: i64) -> Self {
        Self(value)
    }
}

impl From<IntLiteral> for i64 {
    fn from(value: IntLiteral) -> Self {
        value.0
    }
}

/// Optional logical capture binding attached to an anchor.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum CaptureBinding {
    /// Anonymous anchor (not captured).
    Anonymous,
    /// Named logical capture handle.
    Named(CaptureName),
}

/// Correlated edge from one `LineAnchor` to a neighboring `LineAnchor`.
#[derive(Debug, PartialEq, Eq, Hash)]
pub struct LineEdge {
    /// Preceding or following line axis.
    pub axis: LineEdgeAxis,
    /// Quantifier reduction.
    pub seal: BranchCount,
    /// Neighboring line anchor.
    pub target: Box<LineAnchor>,
}

/// Source line anchor delimited by newline boundaries.
#[derive(Debug, PartialEq, Eq, Hash)]
pub struct LineAnchor {
    /// Spatial AST containment filter.
    pub scope: LineScope,
    /// Binding-local lexical tests.
    pub tests: Vec<LexicalTest>,
    /// Neighboring line edges (`Prev` / `Next`).
    pub edges: Vec<LineEdge>,
    /// Optional logical capture binding.
    pub bind: CaptureBinding,
}

/// Language-agnostic file root anchor.
#[derive(Debug, PartialEq, Eq, Hash)]
pub struct FileAnchor {
    /// Whole-file text tests.
    pub tests: Vec<FileTest>,
    /// Correlated context edges.
    pub edges: Vec<ContextEdge>,
    /// Optional logical capture binding.
    pub bind: CaptureBinding,
}

/// Auto-resolved structural or lexical anchor whose `MatchElement` (`Node`, `Token`, or `Element`)
/// is inferred directly from `KindVocabulary`.
#[derive(Debug, PartialEq, Eq, Hash)]
pub struct AutoAnchor {
    /// Allowed syntax kinds (all-node -> `Node`, all-token -> `Token`, mixed/extra -> `Element`).
    pub auto_kinds: KindSelection,
    /// Binding-local structural or lexical tests validated against the resolved element class.
    pub auto_tests: Vec<NodeTest>,
    /// Correlated context edges.
    pub auto_edges: Vec<ContextEdge>,
    /// Optional logical capture binding.
    pub auto_bind: CaptureBinding,
}

/// Unified typed anchor shape.
#[derive(Debug, PartialEq, Eq, Hash)]
pub enum Shape {
    /// Auto-resolved structural or lexical anchor (`Node`, `Token`, or `Element` inferred from `KindVocabulary`).
    Auto(Box<AutoAnchor>),
    /// Source line.
    Line(Box<LineAnchor>),
    /// Whole file.
    File(Box<FileAnchor>),
}

/// Optional explicit equality key on `After`/`Before` sibling edges (otherwise inferred automatically).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum QueryEdgeKeySpec {
    /// Unkeyed or upgraded automatically by canonical edge-key inference.
    Auto,
    /// Explicit equality key between a capture inside `target` and an enclosing capture.
    By {
        /// Capture bound inside the edge target.
        sibling: CaptureName,
        /// Capture bound outside the edge target.
        owner: CaptureName,
        /// Shared indexable property.
        property: FactProperty,
    },
}

/// One correlated structural or lexical context edge.
#[derive(Debug, PartialEq, Eq, Hash)]
pub struct ContextEdge {
    /// Navigation axis.
    pub axis: ContextAxis,
    /// Traversal path modifier (`Direct`, `Through`, `ThroughAny`, `Outside`).
    pub path: ContextPath,
    /// Quantifier seal.
    pub seal: BranchCount,
    /// Optional explicit sibling equality key.
    pub key: QueryEdgeKeySpec,
    /// Target anchor shape.
    pub target: Shape,
}

/// Output span projection for an emitted finding relative to the primary capture.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum EmitExtent {
    /// Preserve the primary capture span unchanged.
    Primary,
    /// Earliest surviving range per source identity.
    First,
    /// Full source line containing the primary capture.
    Line,
    /// Inclusive hull spanning primary through `other`.
    Span(CaptureName),
    /// Use `key`'s witness identity while retaining the primary capture span.
    Keyed(CaptureName),
    /// Custom range between two composable capture bounds.
    Bounds(EmitBound, EmitBound),
}

/// One structural Stage-1 query clause (`File` + `Shape` + `Facts`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct QueryClause {
    /// Root structural or lexical anchor.
    pub root: Shape,
    /// Stage-0 file metadata and path filter.
    pub files: FileFilter,
    /// Conjunctive Stage-4 fact conditions.
    pub conditions: Vec<FactCondition>,
    /// Disjunctive Stage-4 fact condition groups.
    pub or_groups: Vec<FactDisjunction>,
    /// Target language binding (`Default` uses the sole registered provider or stage-0 fan-out).
    pub language: SelectorLanguage,
}

/// One ordered rule arm (emission or subtraction).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum RuleArm {
    /// Emit findings projected from `primary`.
    Emit {
        /// Structural clause.
        clause: QueryClause,
        /// Logical capture projected as physical `Slot(0)`.
        primary: CaptureName,
        /// Output span extent.
        extent: EmitExtent,
        /// Optional suppression policy.
        suppression: SuppressionPolicy,
    },
    /// Exclude projected ranges matching `target` from prior emitted hits.
    Exclude {
        /// Structural clause.
        clause: QueryClause,
        /// Logical capture whose range is subtracted.
        target: CaptureName,
    },
    /// Exclude findings matching witness identity `key` with range `target`.
    ExcludeKeyed {
        /// Structural clause.
        clause: QueryClause,
        /// Logical capture for the projected range.
        target: CaptureName,
        /// Logical capture for the witness identity key.
        key: CaptureName,
    },
    /// Exclude inclusive-hull projected ranges spanning `start..end`.
    ExcludeSpan {
        /// Structural clause.
        clause: QueryClause,
        /// Primary start capture.
        start: CaptureName,
        /// Inclusive end capture.
        end: CaptureName,
    },
    /// Exclude full-line projected ranges containing `target`.
    ExcludeLine {
        /// Structural clause.
        clause: QueryClause,
        /// Logical capture whose containing line range is subtracted.
        target: CaptureName,
    },
    /// Exclude custom projected ranges between `start` and `end` anchored at `primary`.
    ExcludeBounds {
        /// Structural clause.
        clause: QueryClause,
        /// Primary anchor capture.
        primary: CaptureName,
        /// Start endpoint bound.
        start: EmitBound,
        /// End endpoint bound.
        end: EmitBound,
    },
}

/// Complete typed single-file query specification (first arm must be `RuleArm::Emit`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct QuerySpec {
    /// Ordered rule arms.
    pub arms: Vec<RuleArm>,
}

/// Column value expression projected by one Stage-1 `ExtractClauseSpec`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ExtractCellExpr {
    /// Scalar expression (text, number, or file).
    Scalar(FactExpr),
    /// File-qualified byte span of one capture.
    SlotSpan(CaptureName),
    /// File-qualified inclusive hull span across two captures.
    HullSpan(CaptureName, CaptureName),
    /// File-qualified byte span projected by the extraction clause's canonical [`EmitExtent`].
    EmittedSpan,
    /// Stage-1 node/token witness identity projected alongside `EmittedSpan`.
    WitnessIdentity,
}

/// One named output column inside an `ExtractClauseSpec`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ExtractColumnSpec {
    /// Output column name.
    pub name: ColumnName,
    /// Expression computing the column value.
    pub expr: ExtractCellExpr,
}

/// One Stage-1 extraction clause populating rows into a named summary relation.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ExtractClauseSpec {
    /// Structural clause matched per file.
    pub clause: QueryClause,
    /// Optional explicit primary capture projected as physical `Slot(0)` (falls back to root/first column slot when `Anonymous`).
    pub primary: CaptureBinding,
    /// Output span projection extent preserved identically to `RuleArm::Emit`.
    pub extent: EmitExtent,
    /// Target summary relation name.
    pub relation: QueryRelationName,
    /// Ordered projected columns.
    pub columns: Vec<ExtractColumnSpec>,
    /// Optional suppression policy gating extracted rows.
    pub suppression: SuppressionPolicy,
}

/// One bound relation inside a Stage-2 `CompareClauseSpec`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CompareBindingSpec {
    /// Local binding alias referenced by column reads.
    pub alias: CaptureName,
    /// Hosted, built-in (`files`), or Stage-1 extracted relation name.
    pub relation: QueryRelationName,
}

/// Typed Stage-2 scalar expression over bound relation rows.
#[derive(Debug, PartialEq, Eq)]
pub enum CompareValueExpr {
    /// Column read from a bound relation alias.
    Column {
        /// Binding alias.
        alias: CaptureName,
        /// Column name in the binding's relation schema.
        column: ColumnName,
    },
    /// Constant UTF-8 string.
    Text(LiteralText),
    /// Constant signed 64-bit integer.
    Number(IntLiteral),
    /// Constant set of UTF-8 strings.
    TextSet(Vec<LiteralText>),
    /// Constant set of signed 64-bit integers.
    NumberSet(Vec<IntLiteral>),
    /// Fixed-arity tuple of 2 or more scalar expressions.
    Tuple(Vec<Self>),
    /// Fixed-arity constant table of string tuples.
    TupleSet(Vec<Vec<LiteralText>>),
    /// Concatenate two text expressions.
    Concat(Box<Self>, Box<Self>),
    /// Extract capture group 1 of a regex match on a text expression.
    Capture(Box<Self>, RegexPattern),
    /// Lowercase a text expression.
    Lower(Box<Self>),
    /// Strip an exact prefix from a text expression.
    StripPrefix(Box<Self>, LiteralText),
    /// Strip an exact suffix from a text expression.
    StripSuffix(Box<Self>, LiteralText),
    /// Unicode character length of a text expression.
    CharLen(Box<Self>),
    /// Natural sort key of a text expression.
    NaturalKey(Box<Self>),
    /// Checked integer addition.
    Add(Box<Self>, Box<Self>),
    /// Checked integer subtraction.
    Subtract(Box<Self>, Box<Self>),
}

/// Distinct-column selector inside a Stage-2 `ComparePredSpec::Count` predicate.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum CompareDistinctSpec {
    /// Count every matching inner row.
    AllRows,
    /// Count distinct values of one named column on the inner relation.
    DistinctColumn(ColumnName),
}

/// Typed Stage-2 boolean predicate tree.
#[derive(Debug, PartialEq, Eq)]
pub enum ComparePredSpec {
    /// Unconditionally true.
    True,
    /// Logical conjunction.
    And(Box<Self>, Box<Self>),
    /// Logical disjunction.
    Or(Box<Self>, Box<Self>),
    /// Scalar comparison.
    Compare {
        /// Left operand.
        left: CompareValueExpr,
        /// Comparison operator.
        comparison: FactComparison,
        /// Right operand.
        right: CompareValueExpr,
    },
    /// Correlated antijoin (`not exists`).
    NotExists {
        /// Inner relation binding.
        binding: CompareBindingSpec,
        /// Correlated predicate.
        predicate: Box<Self>,
    },
    /// Correlated semijoin (`exists`).
    Exists {
        /// Inner relation binding.
        binding: CompareBindingSpec,
        /// Correlated predicate.
        predicate: Box<Self>,
    },
    /// Correlated group-count predicate (`count`).
    Count {
        /// Inner relation binding.
        binding: CompareBindingSpec,
        /// All rows vs distinct column selector.
        distinct: CompareDistinctSpec,
        /// Correlated predicate.
        predicate: Box<Self>,
        /// Numeric comparison operator.
        comparison: OrderComparison,
        /// Right-hand numeric expression over outer bindings.
        rhs: CompareValueExpr,
    },
    /// Directed-graph cycle predicate.
    Cyclic {
        /// Edge relation name.
        edge_relation: QueryRelationName,
        /// Source vertex column name.
        src_column: ColumnName,
        /// Destination vertex column name.
        dst_column: ColumnName,
        /// Starting vertex expression.
        from_expr: CompareValueExpr,
        /// Target vertex expression.
        to_expr: CompareValueExpr,
    },
    /// Directed-graph distinct reachable destination vertex count predicate.
    ReachableCount {
        /// Edge relation name.
        edge_relation: QueryRelationName,
        /// Source vertex column name.
        src_column: ColumnName,
        /// Destination vertex column name.
        dst_column: ColumnName,
        /// Starting vertex expression.
        from_expr: CompareValueExpr,
        /// Numeric comparison operator applied to the distinct reachable count.
        comparison: OrderComparison,
        /// Right-hand numeric threshold expression.
        rhs: CompareValueExpr,
    },
}

/// Primary finding anchor (`Span` or `File`/`Text` column) emitted by a Stage-2 `CompareClauseSpec`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CompareEmitAnchorSpec {
    /// Binding alias supplying the anchor column.
    pub alias: CaptureName,
    /// Column name supplying the anchor span or file path.
    pub column: ColumnName,
}

/// Optional witness identity column preserving Stage-1 hit cardinality through Stage-2 deduplication.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum CompareWitnessSpec {
    /// No witness identity column.
    Absent,
    /// Column on `alias` holding extracted `WitnessIdentity`.
    Column {
        /// Binding alias supplying the witness column.
        alias: CaptureName,
        /// Column name supplying the witness identity.
        column: ColumnName,
    },
}

/// One structured payload field emitted on each Stage-2 finding.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CompareEmitFieldSpec {
    /// Output payload key.
    pub name: ColumnName,
    /// Expression computing the payload value.
    pub expr: CompareValueExpr,
}

/// One Stage-2 cross-file or hosted-relation comparison clause.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CompareClauseSpec {
    /// Bound relations in declaration order.
    pub compare_bindings: Vec<CompareBindingSpec>,
    /// Join and filter predicate tree.
    pub compare_predicate: ComparePredSpec,
    /// Primary finding anchor column.
    pub compare_anchor: CompareEmitAnchorSpec,
    /// Optional witness identity column preserving Stage-1 cardinality through deduplication.
    pub compare_witness: CompareWitnessSpec,
    /// Structured payload fields.
    pub compare_fields: Vec<CompareEmitFieldSpec>,
}

/// Presence of an optional Stage-1 direct-match query inside a `MultiQuerySpec`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum MatchQueryStage {
    /// No Stage-1 direct-match emission arms.
    Absent,
    /// Stage-1 direct-match query.
    Present(QuerySpec),
}

/// Unified typed 2-stage query specification (Stage-1 match, Stage-1 extract, Stage-2 compare).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MultiQuerySpec {
    /// Optional Stage-1 direct-match query.
    pub match_query: MatchQueryStage,
    /// Stage-1 summary extraction clauses.
    pub extracts: Vec<ExtractClauseSpec>,
    /// Stage-2 cross-file / hosted-relation comparison clauses.
    pub compares: Vec<CompareClauseSpec>,
}
