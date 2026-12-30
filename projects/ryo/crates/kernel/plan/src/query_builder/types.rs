// tastemaker-ignore[idiomatic.arch/file-length]: Cohesive 5-concept typed QuerySpec and MultiQuerySpec AST vocabulary exported as one surface.
//! Passive 5-concept data types for the typed Ryo Query Builder.

use ryo_relations::description::schema::FlowOperator;
use ryo_relations::description::types::SyntaxProperty;

/// Internal owned text storage for query-builder identifiers and literals.
type TextStorage = Box<str>;
/// Internal unsigned count storage.
type CountStorage = usize;
/// Internal signed scalar integer storage.
type IntStorage = i64;

/// Named syntax kind in a language's grammar vocabulary.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct KindName(pub(crate) TextStorage);

/// Named structural field in a language's grammar vocabulary.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QueryFieldName(pub(crate) TextStorage);

/// Operator spelling from a language's fixed operator vocabulary.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OperatorName(pub(crate) TextStorage);

/// Exact UTF-8 literal text operand.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LiteralText(pub(crate) TextStorage);

/// Regular expression pattern literal.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QueryRegex(pub(crate) TextStorage);

/// Wildcard glob pattern literal (`*`, `**`, `?`, `{a,b}`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GlobPattern(pub(crate) TextStorage);

/// Logical capture handle within a query clause or Stage-2 binding alias.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QueryCaptureName(pub(crate) TextStorage);

/// Named Stage-1 extracted or hosted relation.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QueryRelationName(pub(crate) TextStorage);

/// Named column inside a Stage-1 extracted or Stage-2 compared relation.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ColumnName(pub(crate) TextStorage);

/// Scoped suppression directive argument.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DirectiveArg(pub(crate) TextStorage);

/// One-based source line number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LineNumber(pub(crate) CountStorage);

/// Non-negative repetition or threshold count.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QueryRepeatCount(pub(crate) CountStorage);

/// Signed 64-bit scalar integer operand.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QueryInt(pub(crate) IntStorage);

/// Three-state file metadata flag predicate (`executable`, `readable`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FileFlagFilter {
    /// Do not filter on this metadata flag.
    Any,
    /// Require the flag to be raised (`1`).
    Required,
    /// Require the flag to be lowered (`0`).
    Forbidden,
}

/// Stage-0 file metadata and path filter evaluated before parsing any candidate file.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FileFilter {
    /// File path must match these globs.
    pub path_globs: Vec<GlobPattern>,
    /// File path must not match these globs.
    pub exclude_path_globs: Vec<GlobPattern>,
    /// File path must match every regex in this list.
    pub path_matches: Vec<QueryRegex>,
    /// File path must not match any regex in this list.
    pub path_excludes: Vec<QueryRegex>,
    /// File path must start with every prefix in this list.
    pub path_prefixes: Vec<LiteralText>,
    /// File path must end with every suffix in this list.
    pub path_suffixes: Vec<LiteralText>,
    /// Executable bit filter.
    pub executable: FileFlagFilter,
    /// Readability filter.
    pub readable: FileFlagFilter,
    /// Logical module path globs.
    pub module_globs: Vec<GlobPattern>,
}

/// Whole-file text tests attached to a `FileAnchor`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum FileTest {
    /// Exact whole-file text equality.
    Text(LiteralText),
    /// Exact whole-file text set membership.
    TextIn(Vec<LiteralText>),
    /// Negated whole-file text set membership.
    TextNotIn(Vec<LiteralText>),
    /// Exact prefix match on whole-file text.
    StartsWith(LiteralText),
    /// Negated prefix match on whole-file text.
    NotStartsWith(LiteralText),
    /// Exact suffix match on whole-file text.
    EndsWith(LiteralText),
    /// Negated suffix match on whole-file text.
    NotEndsWith(LiteralText),
    /// Regex match over whole-file bytes.
    Matches(QueryRegex),
    /// Regex exclusion over whole-file bytes.
    Excludes(QueryRegex),
    /// Emit group 1 of every regex match in the file (at most one per anchor).
    Capture(QueryRegex),
}

/// Syntax kind selection for structural and lexical anchors.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum KindSelection {
    /// Any kind (valid on edges and discriminated tokens; forbidden on root `Node`/`Element`).
    Any,
    /// Match only the listed kinds.
    Only(Vec<KindName>),
    /// Match every kind except the listed kinds.
    Except(Vec<KindName>),
}

/// Optional logical capture binding attached to an anchor.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum CaptureBinding {
    /// Anonymous anchor (not captured).
    Anonymous,
    /// Named logical capture handle.
    Named(QueryCaptureName),
}

/// Closed ordering and equality comparison operator.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OrderComparison {
    /// Equality (`=`).
    Equal,
    /// Inequality (`!=`).
    Unequal,
    /// Strictly less than (`<`).
    Less,
    /// Less than or equal (`<=`).
    AtMost,
    /// Strictly greater than (`>`).
    Greater,
    /// Greater than or equal (`>=`).
    AtLeast,
}

/// Closed set membership polarity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SetMembership {
    /// Value is in set (`in`).
    In,
    /// Value is not in set (`not in`).
    NotIn,
}

/// Closed regex polarity for inline bounded leaf syntax-property tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RegexPolarity {
    /// Matches regex.
    Matches,
    /// Does not match regex.
    Excludes,
}

/// Domain-typed inline syntax-property test attached directly to a node or token anchor.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum FactInlineTest {
    /// Compare a text-domain syntax property against a literal spelling.
    Text {
        /// Property queried on the matched anchor.
        property: SyntaxProperty,
        /// Ordering/equality operator.
        comparison: OrderComparison,
        /// Constant literal value.
        value: LiteralText,
    },
    /// Check a text-domain syntax property against a constant set of spellings.
    TextSet {
        /// Property queried on the matched anchor.
        property: SyntaxProperty,
        /// Membership polarity.
        membership: SetMembership,
        /// Non-empty set of constant spellings.
        values: Vec<LiteralText>,
    },
    /// Compare a numeric syntax property against a constant integer.
    Number {
        /// Property queried on the matched anchor.
        property: SyntaxProperty,
        /// Ordering/equality operator.
        comparison: OrderComparison,
        /// Constant integer value.
        value: QueryInt,
    },
    /// Apply a regex predicate to an eligible bounded leaf text syntax property.
    Pattern {
        /// Eligible leaf text property.
        property: SyntaxProperty,
        /// Match or exclude polarity.
        polarity: RegexPolarity,
        /// Regular expression pattern.
        pattern: QueryRegex,
    },
}

/// Binding-local structural tests legal on `NodeAnchor` and `ElementAnchor` (zero arbitrary regex on AST text).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum NodeTest {
    /// Operator or modifier tag known at entry.
    Tag(Vec<KindName>),
    /// Exact operator spelling from `tree.operator(node)`.
    Op(Vec<OperatorName>),
    /// Negated operator spelling.
    ExcludeOp(Vec<OperatorName>),
    /// Exact source text equality.
    Text(LiteralText),
    /// Exact source text set membership.
    TextIn(Vec<LiteralText>),
    /// Negated source text set membership.
    TextNotIn(Vec<LiteralText>),
    /// Exact byte prefix match.
    StartsWith(LiteralText),
    /// Negated byte prefix match.
    NotStartsWith(LiteralText),
    /// Exact byte suffix match.
    EndsWith(LiteralText),
    /// Negated byte suffix match.
    NotEndsWith(LiteralText),
    /// One-based start line.
    Line(LineNumber),
    /// Only indentation precedes this anchor on its line.
    LineHead,
    /// Inline typed syntax-property test.
    Fact(FactInlineTest),
    /// Inline correlated join against an enclosing capture binding.
    Join {
        /// Already-bound enclosing capture handle.
        other: QueryCaptureName,
        /// Property read on `other`.
        other_prop: FactProperty,
        /// Property read on this anchor.
        self_prop: FactProperty,
        /// Ordering/equality operator.
        comparison: OrderComparison,
    },
}

/// Binding-local lexical tests legal on `TokenAnchor` and `LineAnchor`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum LexicalTest {
    /// Exact source text equality.
    Text(LiteralText),
    /// Exact source text set membership.
    TextIn(Vec<LiteralText>),
    /// Negated source text set membership.
    TextNotIn(Vec<LiteralText>),
    /// Exact byte prefix match.
    StartsWith(LiteralText),
    /// Negated byte prefix match.
    NotStartsWith(LiteralText),
    /// Exact byte suffix match.
    EndsWith(LiteralText),
    /// Negated byte suffix match.
    NotEndsWith(LiteralText),
    /// One-based start line.
    Line(LineNumber),
    /// Only indentation precedes this anchor on its line.
    LineHead,
    /// Regex search over lexical bytes.
    Matches(QueryRegex),
    /// Regex exclusion over lexical bytes.
    Excludes(QueryRegex),
    /// Emit group 1 of every regex match (at most one per anchor).
    Capture(QueryRegex),
    /// Inline typed syntax-property test.
    Fact(FactInlineTest),
    /// Inline correlated join against an enclosing capture binding.
    Join {
        /// Already-bound enclosing capture handle.
        other: QueryCaptureName,
        /// Property read on `other`.
        other_prop: FactProperty,
        /// Property read on this anchor.
        self_prop: FactProperty,
        /// Ordering/equality operator.
        comparison: OrderComparison,
    },
}

/// Spatial AST-kind containment filter attached to a `LineAnchor`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum LineScope {
    /// Unfiltered source lines.
    Any,
    /// Skip lines contained within or overlapping any AST node of these kinds.
    Outside(Vec<KindName>),
    /// Keep only lines contained within an AST node of these kinds.
    Inside(Vec<KindName>),
}

/// Neighbor axis legal from one `LineAnchor` to an adjacent `LineAnchor`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LineEdgeAxis {
    /// Immediately preceding line.
    Prev,
    /// Immediately following line.
    Next,
}

/// Correlated edge from one `LineAnchor` to a neighboring `LineAnchor`.
#[derive(Debug, PartialEq, Eq, Hash)]
pub struct LineEdge {
    /// Preceding or following line axis.
    pub axis: LineEdgeAxis,
    /// Quantifier reduction.
    pub seal: EdgeSeal,
    /// Neighboring line anchor.
    pub target: Box<LineAnchor>,
}

/// Structural AST node anchor.
#[derive(Debug, PartialEq, Eq, Hash)]
pub struct NodeAnchor {
    /// Allowed syntax kinds.
    pub node_kinds: KindSelection,
    /// Binding-local structural tests.
    pub node_tests: Vec<NodeTest>,
    /// Correlated context edges.
    pub node_edges: Vec<ContextEdge>,
    /// Optional logical capture binding.
    pub node_bind: CaptureBinding,
}

/// Union anchor matching grammar nodes and lexical tokens.
#[derive(Debug, PartialEq, Eq, Hash)]
pub struct ElementAnchor {
    /// Allowed syntax kinds.
    pub element_kinds: KindSelection,
    /// Binding-local structural tests.
    pub element_tests: Vec<NodeTest>,
    /// Correlated context edges.
    pub element_edges: Vec<ContextEdge>,
    /// Optional logical capture binding.
    pub element_bind: CaptureBinding,
}

/// Lexical leaf token anchor.
#[derive(Debug, PartialEq, Eq, Hash)]
pub struct TokenAnchor {
    /// Allowed token kinds.
    pub token_kinds: KindSelection,
    /// Binding-local lexical tests.
    pub token_tests: Vec<LexicalTest>,
    /// Correlated context edges.
    pub token_edges: Vec<ContextEdge>,
    /// Optional logical capture binding.
    pub token_bind: CaptureBinding,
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

/// Unified typed anchor shape.
#[derive(Debug, PartialEq, Eq, Hash)]
pub enum Shape {
    /// Grammar production node.
    Node(Box<NodeAnchor>),
    /// Union of grammar production nodes and lexical tokens.
    Element(Box<ElementAnchor>),
    /// Lexical token.
    Token(Box<TokenAnchor>),
    /// Source line.
    Line(Box<LineAnchor>),
    /// Whole file.
    File(Box<FileAnchor>),
}

/// Structural, sibling, or lexical navigation axis.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ContextAxis {
    /// Direct child with a specific grammar field role.
    Field(QueryFieldName),
    /// Any direct child.
    Child,
    /// Proper descendant.
    Contains,
    /// Immediate enclosing parent node.
    Parent,
    /// Nearest matching ancestor.
    Nearest,
    /// Any enclosing ancestor.
    Ancestor,
    /// Sibling following an earlier witness.
    After,
    /// Sibling preceding a later witness.
    Before,
    /// Immediately preceding sibling.
    Prev,
    /// Immediately following sibling.
    Next,
    /// Immediately preceding non-trivia sibling.
    Prior,
    /// Earlier trivia belonging to this significant sibling.
    Leading,
    /// Primary lexical declaration production bound to the current node.
    Declaration,
    /// Nearest enclosing-scope binding shadowed by the current node.
    Shadowed,
}

/// Child role followed by one wrapper step branch.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum WrapperFieldSpec {
    /// Follow only children with this exact field role.
    Field(QueryFieldName),
    /// Follow any direct child regardless of field role.
    Any,
}

/// One branch of a multi-branch wrapper step traversal.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WrapperBranchSpec {
    /// Wrapper production kind.
    pub wrapper_kind: KindName,
    /// Forwarding child role.
    pub wrapper_field: WrapperFieldSpec,
    /// Optional node-local predicates gating this wrapper step.
    pub wrapper_tests: Vec<NodeTest>,
}

/// Orthogonal traversal path modifier for a `ContextEdge`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ContextPath {
    /// Direct single step.
    Direct,
    /// Unwrap zero or more occurrences of one `(wrapper_kind, field)` wrapper.
    Through {
        /// Wrapper node kind.
        wrapper_kind: KindName,
        /// Forwarding child field.
        field: QueryFieldName,
    },
    /// Unwrap zero or more occurrences matching any branch.
    ThroughAny(Vec<WrapperBranchSpec>),
    /// Stop descending or ascending at any node of these barrier kinds.
    Outside(Vec<KindName>),
}

/// Optional explicit equality key on `After`/`Before` sibling edges (otherwise inferred automatically).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum QueryEdgeKeySpec {
    /// Unkeyed or upgraded automatically by canonical edge-key inference.
    Auto,
    /// Explicit equality key between a capture inside `target` and an enclosing capture.
    By {
        /// Capture bound inside the edge target.
        sibling: QueryCaptureName,
        /// Capture bound outside the edge target.
        owner: QueryCaptureName,
        /// Shared indexable property.
        property: FactProperty,
    },
}

/// Quantifier seal applied at the close of a correlated edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EdgeSeal {
    /// At least one matching target.
    Exists,
    /// Zero matching targets.
    Absent,
    /// Exactly `n` matching targets.
    Count(QueryRepeatCount),
    /// Strictly more than `n` matching targets.
    MoreThan(QueryRepeatCount),
    /// First matching target.
    First,
    /// Last matching target.
    Last,
}

/// One correlated structural or lexical context edge.
#[derive(Debug, PartialEq, Eq, Hash)]
pub struct ContextEdge {
    /// Navigation axis.
    pub axis: ContextAxis,
    /// Traversal path modifier (`Direct`, `Through`, `ThroughAny`, `Outside`).
    pub path: ContextPath,
    /// Quantifier seal.
    pub seal: EdgeSeal,
    /// Optional explicit sibling equality key.
    pub key: QueryEdgeKeySpec,
    /// Target anchor shape.
    pub target: Shape,
}

/// Scalar property read from a captured binding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FactProperty {
    /// Lazy provider syntax/semantic/flow property.
    Fact(SyntaxProperty),
    /// Logical file path.
    File,
    /// Total line count of the current file.
    FileLines,
    /// Executable metadata flag (`0` or `1`).
    FileExecutable,
    /// Logical module path of the current file.
    FileModule,
    /// Readability metadata flag (`0` or `1`).
    FileReadable,
    /// Original source text slice.
    Text,
    /// Direct operator token spelling.
    Op,
    /// Zero-based witness position within a matched field.
    FieldIndex,
    /// Byte start offset.
    Start,
    /// Exclusive byte end offset.
    End,
    /// One-based start line.
    Line,
    /// One-based end line.
    EndLine,
    /// One-based byte column.
    Column,
}

/// Occurrence count test for control-flow path queries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FlowOccurrence {
    /// No path establishes the witness, or a normal path misses it.
    Missing,
    /// One path can observe the witness twice.
    Repeated,
    /// Project the witnesses in reachable instructions.
    Present,
    /// No matching instruction is reachable.
    Absent,
}

/// Witness selection mode for a control-flow instruction selector.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FlowSelection {
    /// Every matching leaf in evaluation order.
    All,
    /// A single explicitly requested zero-based position.
    At(QueryRepeatCount),
}

/// Required closed flow operator attached to one step index of a `FlowSelectorSpec`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FlowStepOperator {
    /// Zero-based index into `FlowSelectorSpec::selector_kinds`.
    pub step_index: QueryRepeatCount,
    /// Closed flow operator required at that step.
    pub operator: FlowOperator,
}

/// Control-flow instruction selector resolved against the grammar vocabulary.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FlowSelectorSpec {
    /// Required nested AST node kinds from root to target site.
    pub selector_kinds: Vec<KindName>,
    /// Optional closed flow operators pinned to specific step indices.
    pub selector_operators: Vec<FlowStepOperator>,
    /// Witness selection mode.
    pub selector_mode: FlowSelection,
}

/// Control-flow reachability query expression.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum PathQuerySpec {
    /// Any control-flow path reaches an implicit/empty block end.
    Void,
    /// Any target kind occurs before `child` inside `parent`.
    Before {
        /// Target AST kinds.
        targets: Vec<KindName>,
        /// Child AST kind.
        child: KindName,
        /// Enclosing parent AST kind.
        parent: KindName,
    },
    /// Occurrence count test over control-flow instruction selectors.
    Count {
        /// Occurrence threshold.
        test: FlowOccurrence,
        /// Instruction selectors.
        selectors: Vec<FlowSelectorSpec>,
    },
}

/// Window series over correlated witnesses of a projected binding.
#[derive(Debug, PartialEq, Eq, Hash)]
pub enum FactSeries {
    /// Source start byte offset of a capture in each row.
    Start(QueryCaptureName),
    /// Numeric syntax property per row.
    Column(QueryCaptureName, SyntaxProperty),
    /// Row-wise subtraction.
    Difference(Box<Self>, Box<Self>),
    /// Maximum in preceding rows by ascending key.
    PriorMax(Box<Self>, Box<Self>),
    /// Arbitrary scalar expression evaluated per row.
    Value(Box<FactExpr>),
}

/// Typed Stage-1 scalar expression over logical captures.
#[derive(Debug, PartialEq, Eq, Hash)]
pub enum FactExpr {
    /// Control-flow reachability predicate.
    Path(PathQuerySpec),
    /// Constant UTF-8 string.
    Text(LiteralText),
    /// Constant set of UTF-8 strings.
    TextSet(Vec<LiteralText>),
    /// Fixed-arity tuple of 2 or more scalar expressions.
    Tuple(Vec<Self>),
    /// Fixed-arity constant table of string tuples.
    TupleSet(Vec<Vec<LiteralText>>),
    /// Constant signed integer.
    Number(QueryInt),
    /// Property read on a logical capture.
    Read(QueryCaptureName, FactProperty),
    /// Source text between two ordered captures.
    Between(QueryCaptureName, QueryCaptureName),
    /// ASCII whitespace gap immediately preceding a capture.
    LeadingGap(QueryCaptureName),
    /// ASCII whitespace gap immediately following a capture.
    TrailingGap(QueryCaptureName),
    /// Remove an exact prefix.
    StripPrefix(Box<Self>, LiteralText),
    /// Remove an exact suffix.
    StripSuffix(Box<Self>, LiteralText),
    /// Concatenate two text expressions.
    Concat(Box<Self>, Box<Self>),
    /// Lowercase text transform.
    Lower(Box<Self>),
    /// Natural sort key encoding embedded ASCII digit runs numerically.
    NaturalKey(Box<Self>),
    /// Unicode character count of a text expression.
    CharLen(Box<Self>),
    /// Non-overlapping regex match count inside a text expression.
    CountMatches(Box<Self>, QueryRegex),
    /// Distinct non-overlapping regex match count inside a text expression.
    DistinctMatches(Box<Self>, QueryRegex),
    /// Count of ancestors of a capture whose kind is in the resolved list.
    AncestorCount(QueryCaptureName, Vec<KindName>),
    /// Count of direct children of a capture whose kind is in the resolved list.
    ChildCount(QueryCaptureName, Vec<KindName>),
    /// Maximum value across witnesses of a projected binding.
    Maximum(FactSeries),
    /// Count of distinct values across correlated witnesses.
    DistinctCount(FactSeries),
    /// Value on the first surviving hit of this clause in file preorder.
    FirstInFile(Box<Self>),
    /// Value on the immediately preceding hit of this clause in file preorder.
    PrevInFile(Box<Self>),
    /// Count of strictly earlier hits in file preorder with an equal value.
    PriorCountInFile(Box<Self>),
    /// Total count of all hits in the file with an equal value.
    CountInFile(Box<Self>),
    /// Checked integer sum.
    Add(Box<Self>, Box<Self>),
    /// Checked integer difference.
    Subtract(Box<Self>, Box<Self>),
}

/// Comparison operator for Stage-1 and Stage-2 conditions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FactComparison {
    /// Equality (`=`).
    Equal,
    /// Inequality (`!=`).
    Unequal,
    /// Less than (`<`).
    Less,
    /// Less than or equal (`<=`).
    AtMost,
    /// Greater than (`>`).
    Greater,
    /// Greater than or equal (`>=`).
    AtLeast,
    /// Regex search.
    Matches,
    /// Regex exclusion.
    Excludes,
    /// Exact set membership.
    In,
    /// Negated exact set membership.
    NotIn,
    /// Exact byte prefix match.
    StartsWith,
    /// Negated exact byte prefix match.
    NotStartsWith,
    /// Exact byte suffix match.
    EndsWith,
    /// Negated exact byte suffix match.
    NotEndsWith,
    /// Wildcard glob match.
    Glob,
    /// Negated wildcard glob match.
    NotGlob,
}

/// Single Stage-1 `where` condition over `FactExpr`s.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FactCondition {
    /// Left operand.
    pub lhs: FactExpr,
    /// Comparison operator.
    pub op: FactComparison,
    /// Right operand.
    pub rhs: FactExpr,
}

/// Disjunctive Stage-1 `where` group satisfied when any branch holds completely.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FactDisjunction {
    /// Non-empty branches; each branch is a conjunction of `FactCondition`s.
    pub branches: Vec<Vec<FactCondition>>,
}

/// Endpoint coordinate derived from one logical capture.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum EmitBound {
    /// Start byte offset of capture.
    Start(QueryCaptureName),
    /// Exclusive end byte offset of capture.
    End(QueryCaptureName),
    /// Start of line containing capture's start.
    LineStart(QueryCaptureName),
    /// Byte offset immediately following line terminator after capture's end.
    NextLine(QueryCaptureName),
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
    Span(QueryCaptureName),
    /// Use `key`'s witness identity while retaining the primary capture span.
    Keyed(QueryCaptureName),
    /// Custom range between two composable capture bounds.
    Bounds(EmitBound, EmitBound),
}

/// Scope anchor for scoped attribute suppression.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum SuppressionScope {
    /// Resolve scoped attributes over the emitted finding range.
    Finding,
    /// Resolve scoped attributes over an enclosing logical capture.
    Binding(QueryCaptureName),
}

/// Suppression policy attached to an emission arm or extraction clause.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum SuppressionPolicy {
    /// Emit unconditionally.
    None,
    /// Scoped language attribute suppression (when supported by provider capabilities).
    Scoped {
        /// Attribute argument (e.g. comma-separated allow targets).
        argument: DirectiveArg,
        /// Scope anchor.
        scope: SuppressionScope,
    },
    /// Pack-defined comment directive suppression grammar.
    Comments {
        /// Rule identifiers matching suppression directives.
        rules: Vec<LiteralText>,
        /// Anchored directive regex containing an action capture group.
        directive: QueryRegex,
        /// Entry regex extracting individual rule identifiers.
        entry: QueryRegex,
    },
    /// Audit unused or duplicate directives in the comment suppression grammar.
    AuditComments {
        /// Rule identifiers that self-suppress this audit rule.
        rules: Vec<LiteralText>,
        /// Anchored directive regex containing an action capture group.
        directive: QueryRegex,
        /// Entry regex extracting individual rule identifiers.
        entry: QueryRegex,
    },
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
}

/// One ordered rule arm (emission or subtraction).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum RuleArm {
    /// Emit findings projected from `primary`.
    Emit {
        /// Structural clause.
        clause: QueryClause,
        /// Logical capture projected as physical `Slot(0)`.
        primary: QueryCaptureName,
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
        target: QueryCaptureName,
    },
    /// Exclude findings matching witness identity `key` with range `target`.
    ExcludeKeyed {
        /// Structural clause.
        clause: QueryClause,
        /// Logical capture for the projected range.
        target: QueryCaptureName,
        /// Logical capture for the witness identity key.
        key: QueryCaptureName,
    },
    /// Exclude inclusive-hull projected ranges spanning `start..end`.
    ExcludeSpan {
        /// Structural clause.
        clause: QueryClause,
        /// Primary start capture.
        start: QueryCaptureName,
        /// Inclusive end capture.
        end: QueryCaptureName,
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
    SlotSpan(QueryCaptureName),
    /// File-qualified inclusive hull span across two captures.
    HullSpan(QueryCaptureName, QueryCaptureName),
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
    pub alias: QueryCaptureName,
    /// Hosted, built-in (`files`), or Stage-1 extracted relation name.
    pub relation: QueryRelationName,
}

/// Typed Stage-2 scalar expression over bound relation rows.
#[derive(Debug, PartialEq, Eq, Hash)]
pub enum CompareValueExpr {
    /// Column read from a bound relation alias.
    Column {
        /// Binding alias.
        alias: QueryCaptureName,
        /// Column name in the binding's relation schema.
        column: ColumnName,
    },
    /// Constant UTF-8 string.
    Text(LiteralText),
    /// Constant signed 64-bit integer.
    Number(QueryInt),
    /// Constant set of UTF-8 strings.
    TextSet(Vec<LiteralText>),
    /// Constant set of signed 64-bit integers.
    NumberSet(Vec<QueryInt>),
    /// Fixed-arity tuple of 2 or more scalar expressions.
    Tuple(Vec<Self>),
    /// Fixed-arity constant table of string tuples.
    TupleSet(Vec<Vec<LiteralText>>),
    /// Concatenate two text expressions.
    Concat(Box<Self>, Box<Self>),
    /// Extract capture group 1 of a regex match on a text expression.
    Capture(Box<Self>, QueryRegex),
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
#[derive(Debug, PartialEq, Eq, Hash)]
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
}

/// Primary finding anchor (`Span` or `File`/`Text` column) emitted by a Stage-2 `CompareClauseSpec`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CompareEmitAnchorSpec {
    /// Binding alias supplying the anchor column.
    pub alias: QueryCaptureName,
    /// Column name supplying the anchor span or file path.
    pub column: ColumnName,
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
