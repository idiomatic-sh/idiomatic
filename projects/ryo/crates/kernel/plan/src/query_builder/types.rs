//! Consumer-facing passive value types for fluent query building (`ryo::select` and `query_builder`).

use ryo_relations::description::schema::FlowOperator;
use ryo_relations::description::types::{LanguageName, SyntaxProperty};

type TextStorage = Box<str>;
type CountStorage = usize;
type IntStorage = i64;

/// Syntax kind identifier resolved against a provider's vocabulary.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct KindName(pub(crate) TextStorage);

/// Named structural field in a language's grammar vocabulary.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AstFieldName(pub(crate) TextStorage);

/// Operator spelling from a language's fixed operator vocabulary.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OperatorName(pub(crate) TextStorage);

/// Exact UTF-8 literal text operand.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LiteralText(pub(crate) TextStorage);

/// Regular expression pattern literal.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RegexPattern(pub(crate) TextStorage);

/// Wildcard glob pattern literal (`*`, `**`, `?`, `{a,b}`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GlobPattern(pub(crate) TextStorage);

/// Logical capture handle binding a matched node or cross-file relation alias.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CaptureName(pub(crate) TextStorage);

/// Scoped suppression directive argument.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DirectiveArg(pub(crate) TextStorage);

/// One-based source line number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LineNumber(pub(crate) CountStorage);

/// Non-negative repetition or threshold count.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RepeatCount(pub(crate) CountStorage);

/// Signed 64-bit scalar integer operand.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct IntLiteral(pub(crate) IntStorage);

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

/// Target language binding for a `Selector` or query clause inside multi-language queries.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum SelectorLanguage {
    /// Inherit the sole registered provider (or match path/contents/line queries across all files).
    Default,
    /// Match exclusively against the registered provider whose language equals this name.
    Named(LanguageName),
}

/// File metadata and path filter evaluated before parsing any candidate file.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FileFilter {
    /// File path must match these globs.
    pub path_globs: Vec<GlobPattern>,
    /// File path must not match these globs.
    pub exclude_path_globs: Vec<GlobPattern>,
    /// File path must match every regex in this list.
    pub path_matches: Vec<RegexPattern>,
    /// File path must not match any regex in this list.
    pub path_excludes: Vec<RegexPattern>,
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

/// Whole-file text predicates evaluated over raw file contents.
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
    Matches(RegexPattern),
    /// Regex exclusion over whole-file bytes.
    Excludes(RegexPattern),
    /// Emit group 1 of every regex match in the file (at most one per anchor).
    Capture(RegexPattern),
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

/// Domain-typed inline syntax-property test attached directly to an anchor.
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
        value: IntLiteral,
    },
    /// Apply a regex predicate to an eligible bounded leaf text syntax property.
    Pattern {
        /// Eligible leaf text property.
        property: SyntaxProperty,
        /// Match or exclude polarity.
        polarity: RegexPolarity,
        /// Regular expression pattern.
        pattern: RegexPattern,
    },
}

/// Spatial AST-kind containment filter restricting which source lines a line selector visits.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum LineScope {
    /// Unfiltered source lines.
    Any,
    /// Skip lines contained within or overlapping any AST node of these kinds.
    Outside(Vec<KindName>),
    /// Keep only lines contained within an AST node of these kinds.
    Inside(Vec<KindName>),
}

/// Endpoint coordinate derived from one logical capture.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum EmitBound {
    /// Start byte offset of capture.
    Start(CaptureName),
    /// Exclusive end byte offset of capture.
    End(CaptureName),
    /// Start of line containing capture's start.
    LineStart(CaptureName),
    /// Byte offset immediately following line terminator after capture's end.
    NextLine(CaptureName),
}

/// Scope anchor for scoped attribute suppression.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum SuppressionScope {
    /// Resolve scoped attributes over the emitted finding range.
    Finding,
    /// Resolve scoped attributes over an enclosing logical capture.
    Binding(CaptureName),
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
        directive: RegexPattern,
        /// Entry regex extracting individual rule identifiers.
        entry: RegexPattern,
    },
    /// Audit unused or duplicate directives in the comment suppression grammar.
    AuditComments {
        /// Rule identifiers that self-suppress this audit rule.
        rules: Vec<LiteralText>,
        /// Anchored directive regex containing an action capture group.
        directive: RegexPattern,
        /// Entry regex extracting individual rule identifiers.
        entry: RegexPattern,
    },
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
    At(RepeatCount),
}

/// Required closed flow operator attached to one step index of a `FlowSelector`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FlowStepOperator {
    /// Zero-based index into `FlowSelector::selector_kinds`.
    pub step_index: RepeatCount,
    /// Closed flow operator required at that step.
    pub operator: FlowOperator,
}

/// Control-flow instruction selector resolved against the grammar vocabulary.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FlowSelector {
    /// Required nested AST node kinds from root to target site.
    pub selector_kinds: Vec<KindName>,
    /// Optional closed flow operators pinned to specific step indices.
    pub selector_operators: Vec<FlowStepOperator>,
    /// Witness selection mode.
    pub selector_mode: FlowSelection,
}

/// Control-flow reachability query expression.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum PathQuery {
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
        selectors: Vec<FlowSelector>,
    },
}

/// Syntax kind selection for structural and lexical selectors.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum KindSelection {
    /// Match any kind (valid on nested branches; forbidden on a root AST selector).
    Any,
    /// Match only the listed kinds.
    Only(Vec<KindName>),
    /// Match every kind except the listed kinds (valid on nested branches; forbidden on a root AST selector).
    Except(Vec<KindName>),
}

/// Lexical predicates evaluated against a matched source line.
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
    Matches(RegexPattern),
    /// Regex exclusion over lexical bytes.
    Excludes(RegexPattern),
    /// Emit group 1 of every regex match (at most one per anchor).
    Capture(RegexPattern),
    /// Inline typed syntax-property test.
    Fact(FactInlineTest),
    /// Inline correlated join against an enclosing capture binding.
    Join {
        /// Already-bound enclosing capture handle.
        other: CaptureName,
        /// Property read on `other`.
        other_prop: FactProperty,
        /// Property read on this anchor.
        self_prop: FactProperty,
        /// Ordering/equality operator.
        comparison: OrderComparison,
    },
}

/// Node-local predicate evaluated on a matched syntax node or token.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum NodeTest {
    /// Operator or modifier tag known at entry (valid when resolved to `Node` or `Element`).
    Tag(Vec<KindName>),
    /// Exact operator spelling from `tree.operator(node)` (valid when resolved to `Node` or `Element`).
    Op(Vec<OperatorName>),
    /// Negated operator spelling (valid when resolved to `Node` or `Element`).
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
    /// Regex search over lexical bytes (valid only when resolved to `Token`).
    Matches(RegexPattern),
    /// Regex exclusion over lexical bytes (valid only when resolved to `Token`).
    Excludes(RegexPattern),
    /// Emit group 1 of every regex match (valid only when resolved to `Token`; at most one per anchor).
    Capture(RegexPattern),
    /// Inline typed syntax-property test.
    Fact(FactInlineTest),
    /// Inline correlated join against an enclosing capture binding.
    Join {
        /// Already-bound enclosing capture handle.
        other: CaptureName,
        /// Property read on `other`.
        other_prop: FactProperty,
        /// Property read on this anchor.
        self_prop: FactProperty,
        /// Ordering/equality operator.
        comparison: OrderComparison,
    },
}

/// Structural, sibling, or lexical navigation axis.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ContextAxis {
    /// Direct child with a specific grammar field role.
    Field(AstFieldName),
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
        field: AstFieldName,
    },
    /// Unwrap zero or more occurrences matching any branch.
    ThroughAny(Vec<WrapperBranch>),
    /// Stop descending or ascending at any node of these barrier kinds.
    Outside(Vec<KindName>),
}

/// Quantifier seal applied at the close of a correlated edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BranchCount {
    /// At least one matching target.
    Exists,
    /// Zero matching targets.
    Absent,
    /// Exactly `n` matching targets.
    Count(RepeatCount),
    /// Strictly more than `n` matching targets.
    MoreThan(RepeatCount),
    /// First matching target.
    First,
    /// Last matching target.
    Last,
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

/// Window series over correlated witnesses of a projected binding.
#[derive(Eq)]
pub enum FactSeries {
    /// Source start byte offset of a capture in each row.
    Start(CaptureName),
    /// Numeric syntax property per row.
    Column(CaptureName, SyntaxProperty),
    /// Row-wise subtraction.
    Difference(Box<Self>, Box<Self>),
    /// Maximum in preceding rows by ascending key.
    PriorMax(Box<Self>, Box<Self>),
    /// Arbitrary scalar expression evaluated per row.
    Value(Box<FactExpr>),
}

/// Typed scalar expression evaluated over captured syntax nodes and properties.
#[derive(Eq)]
pub enum FactExpr {
    /// Control-flow reachability predicate.
    Path(PathQuery),
    /// Constant UTF-8 string.
    Text(LiteralText),
    /// Constant set of UTF-8 strings.
    TextSet(Vec<LiteralText>),
    /// Fixed-arity tuple of 2 or more scalar expressions.
    Tuple(Vec<Self>),
    /// Fixed-arity constant table of string tuples.
    TupleSet(Vec<Vec<LiteralText>>),
    /// Constant signed integer.
    Number(IntLiteral),
    /// Property read on a logical capture.
    Read(CaptureName, FactProperty),
    /// Source text between two ordered captures.
    Between(CaptureName, CaptureName),
    /// ASCII whitespace gap immediately preceding a capture.
    LeadingGap(CaptureName),
    /// ASCII whitespace gap immediately following a capture.
    TrailingGap(CaptureName),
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
    CountMatches(Box<Self>, RegexPattern),
    /// Distinct non-overlapping regex match count inside a text expression.
    DistinctMatches(Box<Self>, RegexPattern),
    /// Count of ancestors of a capture whose kind is in the resolved list.
    AncestorCount(CaptureName, Vec<KindName>),
    /// Count of direct children of a capture whose kind is in the resolved list.
    ChildCount(CaptureName, Vec<KindName>),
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

/// Comparison operator used in scalar fact and cross-file conditions.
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

/// Single scalar `where` predicate comparing two `FactExpr`s.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FactCondition {
    /// Left operand.
    pub lhs: FactExpr,
    /// Comparison operator.
    pub op: FactComparison,
    /// Right operand.
    pub rhs: FactExpr,
}

/// Disjunctive `where` group satisfied when any branch holds completely.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FactDisjunction {
    /// Non-empty branches; each branch is a conjunction of `FactCondition`s.
    pub branches: Vec<Vec<FactCondition>>,
}

/// Child role followed by one wrapper step branch.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum WrapperField {
    /// Follow only children with this exact field role.
    Field(AstFieldName),
    /// Follow any direct child regardless of field role.
    Any,
}

/// One branch of a multi-branch wrapper step traversal.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WrapperBranch {
    /// Wrapper production kind.
    pub wrapper_kind: KindName,
    /// Forwarding child role.
    pub wrapper_field: WrapperField,
    /// Optional node-local predicates gating this wrapper step.
    pub wrapper_tests: Vec<NodeTest>,
}
