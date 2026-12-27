//! Typed, file-local shapes with provider positions substituted for words.

mod lifecycle;

use ryo_relations::cells::types::Integer;
use ryo_relations::description::types::{FlowOperator, SuppressionKind, SyntaxProperty};

use ryo_relations::description::types::{FieldCode, KindBits};
use ryo_ryoql::pattern::types::PatternError;
use ryo_ryoql::pattern::types::{OccurrenceTest, WitnessSelection};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::collections::BTreeMap;

/// Structural compilation rejects unresolved names before any source opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PatternFault {
    /// Malformed source.
    Syntax(PatternError),
    /// Unknown suppression mechanism.
    Suppression(WordText),
    /// Unknown provider kind.
    Kind(WordText),
    /// Unknown provider field.
    Field(WordText),
    /// Unknown or recursive definition.
    Definition(WordText),
    /// Duplicate declaration.
    Duplicate(WordText),
    /// Unbound or non-projectable output.
    Binding(WordText),
    /// An element has an incompatible property or child.
    Element,
    /// A number exceeds the operand representation.
    Range,
}

/// Which captured range survives a structural match.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CaptureMode {
    /// The output is this node.
    Project,
    /// Secondary user-declared binding required by a condition or composite span.
    Operand(Count),
    /// Compiler-synthesized key slot used solely for `EdgeKey::Equal` indexing and verification
    /// (never contributes to user capture export or window row multiplicity).
    KeyOnly(Count),
    /// Only nested captures can reach the result.
    Local,
}

/// Correlated reduction at scope close.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Seal {
    /// At least one matching element.
    Exists,
    /// No matching element.
    Absent,
    /// Exactly the given number.
    Count(Count),
    /// Strict lower bound.
    MoreThan(Count),
    /// First matching child.
    First,
    /// Last matching child.
    Last,
}

/// A navigation in the input nesting order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Navigation {
    /// Direct child with a specific role.
    Field(FieldCode),
    /// Any direct child.
    Child,
    /// Proper descendant.
    Descendant,
    /// Nearest matching ancestor.
    Nearest,
    /// Immediate enclosing node.
    Parent,
    /// Any enclosing production.
    Ancestor,
    /// The current element follows a witness.
    After,
    /// The current element precedes a witness.
    Before,
    /// Immediately preceding sibling.
    Prev,
    /// Immediately preceding non-trivia sibling.
    Prior,
    /// Earlier trivia belonging to this significant sibling.
    Leading,
    /// Immediately following sibling.
    Next,
    /// Primary lexical declaration production bound to the current node.
    Declaration,
    /// Nearest enclosing-scope binding shadowed by the current node's lexical binding.
    Shadowed,
}

/// Zero or more iterations of one named wrapper.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Wrapper {
    /// Wrapper kind.
    pub kind: KindBits,
    /// Forwarding role.
    pub field: FieldCode,
}

/// Target child role followed by one wrapper step branch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WrapperField {
    /// Follow only children with this exact field role.
    Field(FieldCode),
    /// Follow any direct child regardless of field role (`Kind._`).
    Any,
}

/// One branch of a multi-branch, unfielded, or predicated wrapper step.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WrapperBranch {
    /// Wrapper production kind.
    pub kind: KindBits,
    /// Child role followed on each iteration.
    pub field: WrapperField,
    /// Optional node-local predicates gating this wrapper step.
    pub tests: Vec<StructuralTest>,
}

/// Repeated transitions between this node and a child.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum EdgePath {
    /// One edge.
    Direct,
    /// Follow the indicated role through zero or more wrappers.
    Through(Wrapper),
    /// Follow any matching wrapper branch through zero or more wrappers.
    ThroughAny(Vec<WrapperBranch>),
    /// Stop descending at these kinds.
    Outside(Vec<KindBits>),
}

/// Optional equality key constraining `After` / `Before` sibling lookups to O(N) indexed probes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EdgeKey {
    /// Unkeyed edge.
    Unkeyed,
    /// Equality key between a slot bound inside `target` and an enclosing slot.
    Equal {
        /// Slot bound inside `target`.
        sibling: Count,
        /// Slot bound outside `target`.
        owner: Count,
        /// Shared key property.
        property: MatchProperty,
    },
}

/// Correlated nested match.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct StructuralEdge {
    /// Target relation in the nested stream.
    pub navigation: Navigation,
    /// Optional path between the child and the match.
    pub through: EdgePath,
    /// Reduction at close.
    pub seal: Seal,
    /// Optional equality key inferred from `where` for sibling lookups.
    pub key: EdgeKey,
    /// Nested shape.
    pub target: StructuralMatch,
}

/// Constant value in an inline binding-local syntax-property test.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum StructuralFactValue {
    /// Constant UTF-8 text spelling.
    Bytes(WordText),
    /// Exact set of UTF-8 text spellings.
    ByteSet(Vec<WordText>),
    /// Constant signed integer.
    Number(Integer),
}

/// Cost-ordered tests are selected only within a single binding.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum StructuralTest {
    /// Match the original bytes.
    Matches(WordText),
    /// Exclude a byte pattern.
    Excludes(WordText),
    /// Emit the first group of every occurrence.
    Capture(WordText),
    /// Operator or modifier known at entry.
    Tag(Vec<KindBits>),
    /// Exact operator spelling read from `tree.operator(node)` (`n.op = "&&"` / `n.op in [...]`).
    OpSpelling(Vec<WordText>),
    /// Negated exact operator spelling (`n.op not in [...]`).
    ExcludeOpSpelling(Vec<WordText>),
    /// Original source bytes.
    Source(WordText),
    /// Exact byte-set match (`n.text in [...]`).
    SourceOneOf(Vec<WordText>),
    /// Negated exact byte-set match (`n.text not in [...]`).
    ExcludeSourceOneOf(Vec<WordText>),
    /// Exact byte prefix match (`n.text starts_with "..."`).
    StartsWith(WordText),
    /// Negated exact byte prefix match (`n.text not starts_with "..."`).
    NotStartsWith(WordText),
    /// Exact byte suffix match (`n.text ends_with "..."`).
    EndsWith(WordText),
    /// Negated exact byte suffix match (`n.text not ends_with "..."`).
    NotEndsWith(WordText),
    /// One-based start line.
    Line(Count),
    /// Only indentation may precede this element on its line.
    LineHead,
    /// Inline typed syntax-property test evaluated on this node/token.
    Fact {
        /// Property queried on the matched element.
        property: SyntaxProperty,
        /// Comparison operator.
        comparison: Comparison,
        /// Literal value compared against the property.
        value: StructuralFactValue,
    },
    /// Correlated comparison against an already-bound enclosing capture slot.
    Join {
        /// Outer or earlier-sibling capture slot index.
        other_slot: Count,
        /// Property read on `other_slot`.
        other_prop: MatchProperty,
        /// Property read on this nested element.
        self_prop: MatchProperty,
        /// Comparison operator (`=`, `!=`, `<`, `<=`, `>`, `>=`).
        comparison: Comparison,
    },
}

/// Input events selected by a compiled transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MatchElement {
    /// Grammar production.
    Node,
    /// Lexical leaf.
    Token,
    /// A union of grammar nodes and lexical leaves.
    Element,
    /// Language-agnostic file root anchor.
    File,
    /// One source line delimited by newline boundaries.
    Line,
}

/// Spatial AST-kind containment filter attached to a `line` root (`outside(...)` / `inside(...)`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum LineSpatialFilter {
    /// Unfiltered source lines.
    Any,
    /// Skip lines contained within or overlapping any AST node of these kinds.
    Outside(Vec<KindBits>),
    /// Keep only lines contained within an AST node of these kinds.
    Inside(Vec<KindBits>),
}

/// One first-class structural plan node.
#[derive(Debug, PartialEq, Eq, Hash)]
pub struct StructuralMatch {
    /// Element category bound by this state.
    pub element: MatchElement,
    /// Allowed provider kinds.
    pub kinds: Vec<KindBits>,
    /// Optional spatial containment filter on a `line` root.
    pub line_spatial: LineSpatialFilter,
    /// Binding-local property tests.
    pub tests: Vec<StructuralTest>,
    /// Scoped child and ancestor requirements.
    pub edges: Vec<StructuralEdge>,
    /// Output slot selection.
    pub capture: CaptureMode,
}

/// Scope used to resolve a policy request.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PolicyScope {
    /// The final diagnostic range.
    Finding,
    /// An enclosing capture.
    Binding(Count),
}

/// Pack-defined suppression request.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PolicyRequest {
    /// Policy identifier.
    pub kind: SuppressionKind,
    /// Parameter retained for the first surviving candidate.
    pub argument: WordText,
    /// Scope anchor, when distinct from the emitted range.
    pub owner: PolicyScope,
}

/// Demand attached to a successful projection.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum EmissionPolicy {
    /// Publish the projection as it stands.
    Unconditional,
    /// Run a policy over the projected slot.
    Suppress(PolicyRequest),
    /// Pack-defined comment grammar.
    Comments {
        /// Rule identifiers to match in the list (any match suppresses the finding).
        rules: Box<[WordText]>,
        /// Anchored action and list captures over the comment body.
        directive: WordText,
        /// Extract a name from each entry.
        entry: WordText,
    },
    /// Audit unused or duplicate directives in the pack-defined comment grammar.
    AuditComments {
        /// Rule identifiers that self-suppress this audit rule.
        rules: Box<[WordText]>,
        /// Anchored action and list captures over the comment body.
        directive: WordText,
        /// Extract a name from each entry.
        entry: WordText,
    },
}

/// A file-local match followed by candidate publication.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MatchPlan {
    /// One required branch.
    pub first: MatchClause,
    /// Further ways of deriving a result of this rule.
    pub alternatives: Vec<MatchClause>,
}

/// Disjunctive `where` group (`(branch1 or branch2)`), satisfied when any branch holds completely.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OrBranches(pub Vec<Vec<MatchCondition>>);

/// A single projection over a bound pattern.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MatchClause {
    /// Root matching shape.
    pub root: StructuralMatch,
    /// Projection of the bound ranges.
    pub extent: MatchExtent,
    /// Conjunction over successful bindings.
    pub conditions: Vec<MatchCondition>,
    /// Disjunctive `where` groups evaluated after the match.
    pub or_groups: Vec<OrBranches>,
    /// Demand attached to this emission only.
    pub suppression: EmissionPolicy,
}

/// Endpoint coordinate derived from one captured binding slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SpanBound {
    /// Start byte offset of the captured binding.
    Start(Count),
    /// Exclusive end byte offset of the captured binding.
    End(Count),
    /// Byte offset of the beginning of the line containing the binding's start.
    LineStart(Count),
    /// Byte offset immediately following the line terminator after the binding's end.
    NextLine(Count),
}

/// Output range relative to the primary binding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MatchExtent {
    /// Remove projected ranges present in this arm from the rule output.
    Exclude(Count),
    /// Remove inclusive-hull projected ranges spanning through the other binding.
    ExcludeSpan(Count),
    /// Earliest surviving range per source identity.
    First,
    /// Preserve the first binding unchanged.
    Single,
    /// Full source line containing the primary binding (excluding trailing line break).
    Line,
    /// Include both endpoints.
    Span(Count),
    /// Use the witness identity while retaining the projected span.
    Keyed(Count),
    /// Projected range between two composable binding bounds.
    Bounds(SpanBound, SpanBound),
}

/// A scalar derived from a captured range.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MatchProperty {
    /// Candidate-local provider fact.
    Fact(SyntaxProperty),
    /// Logical file name.
    File,
    /// Total line count of the current file.
    FileLines,
    /// Whether the current file is marked executable (`0` or `1`).
    FileExecutable,
    /// Logical module path of the current file, or empty if absent.
    FileModule,
    /// Whether the current file could be read (`0` or `1`).
    FileReadable,
    /// Original source.
    Text,
    /// Direct operator token spelling (`tree.operator(node)`).
    Op,
    /// Zero-based witness position within a matched field.
    FieldIndex,
    /// Byte start.
    Start,
    /// Exclusive byte end.
    End,
    /// One-based start line.
    Line,
    /// One-based final line.
    EndLine,
    /// One-based byte column.
    Column,
}

/// Numeric columns over the witnesses of a single projected binding.
#[derive(Debug, PartialEq, Eq, Hash)]
pub enum Series {
    /// Source start of a binding in each row.
    Start(Count),
    /// One numeric fact per row.
    Column(Count, SyntaxProperty),
    /// Row-wise subtraction.
    Difference(Box<Self>, Box<Self>),
    /// Maximum in preceding rows by ascending key. The first row seeds itself.
    PriorMax(Box<Self>, Box<Self>),
    /// Arbitrary scalar expression evaluated per row (numeric or text).
    Value(Box<MatchValue>),
}

/// Vocabulary-bound flow instruction selector resolved to `KindBits` and closed `FlowOperator` during planning.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BoundInstructionSelector {
    /// Required nested AST node kinds from root to target site.
    pub kinds: Vec<KindBits>,
    /// Required closed flow operator per step index (validated against vocabulary during planning).
    pub operators: BTreeMap<Count, FlowOperator>,
    /// Which matching occurrence(s) to select.
    pub selection: WitnessSelection,
}

/// Vocabulary-bound control-flow reachability query lowered from `ryo_ryoql::PathQuery`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum BoundPathQuery {
    /// Any control-flow path reaches an implicit/empty block end.
    Void,
    /// Any target kind occurs before `child` inside `parent`.
    Before(Vec<KindBits>, KindBits, KindBits),
    /// Occurrence count test over instruction selectors.
    Count(OccurrenceTest, Vec<BoundInstructionSelector>),
}

/// Typed scalar expression over a candidate.
#[derive(Debug, PartialEq, Eq, Hash)]
pub enum MatchValue {
    /// A predicate whose kinds belong to this grammar.
    Path(BoundPathQuery),
    /// Constant bytes.
    Bytes(WordText),
    /// Exact set of constant byte spellings (`["a", "b"]`).
    ByteSet(Vec<WordText>),
    /// Parenthesized tuple of 2 or more scalar expressions (`(a, b, ...)`).
    Tuple(Vec<Self>),
    /// Fixed-arity constant tuple lookup table (`[("a", "b"), ...]`).
    TupleSet(Vec<Vec<WordText>>),
    /// Constant signed integer.
    Number(Integer),
    /// Indexed capture.
    Read(Count, MatchProperty),
    /// Text between ordered captures.
    Between(Count, Count),
    /// ASCII whitespace gap immediately preceding a captured binding.
    LeadingGap(Count),
    /// ASCII whitespace gap immediately following a captured binding.
    TrailingGap(Count),
    /// Remove one exact prefix.
    StripPrefix(Box<Self>, WordText),
    /// Remove an exact suffix.
    StripSuffix(Box<Self>, WordText),
    /// Concatenate two text expressions.
    Concat(Box<Self>, Box<Self>),
    /// Lowercase text transform.
    Lower(Box<Self>),
    /// Natural sort key encoding embedded ASCII digit runs numerically.
    NaturalKey(Box<Self>),
    /// Unicode character count (or byte length for non-UTF-8) of a text expression.
    CharLen(Box<Self>),
    /// Non-overlapping regex match count inside a text expression.
    CountMatches(Box<Self>, WordText),
    /// Distinct non-overlapping regex match count inside a text expression.
    DistinctMatches(Box<Self>, WordText),
    /// Count of ancestors of a captured binding whose kind is in the resolved kind list.
    AncestorCount(Count, Vec<KindBits>),
    /// Count of direct children of a captured binding whose kind is in the resolved kind list.
    ChildCount(Count, Vec<KindBits>),
    /// Largest value across witnesses for a projected binding.
    Maximum(Series),
    /// Number of distinct values across correlated witnesses.
    DistinctCount(Series),
    /// Value of the inner expression on the first surviving hit of this clause in file preorder.
    FirstInFile(Box<Self>),
    /// Value of the inner expression on the immediately preceding hit of this clause in file preorder.
    PrevInFile(Box<Self>),
    /// Count of strictly earlier hits of this clause in file preorder with an equal inner value.
    PriorCountInFile(Box<Self>),
    /// Total count of all hits of this clause in the file with an equal inner value.
    CountInFile(Box<Self>),
    /// Checked sum.
    Add(Box<Self>, Box<Self>),
    /// Checked difference.
    Subtract(Box<Self>, Box<Self>),
}

/// Static RyoQL construct cost profile emitted for every lowered `MatchPlan` (`EXPLAIN`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PlanProfile {
    /// Total alternative clauses in this plan (`1 + alternatives.len()`).
    pub clauses: Count,
    /// Clauses anchored on a lexical token or mixed element (`Token` / `Element`).
    pub token_root_clauses: Count,
    /// Total descendant (`contains`) edges across all clauses.
    pub descendant_edges: Count,
    /// Total ancestor (`ancestor` / `nearest`) edges across all clauses.
    pub ancestor_edges: Count,
    /// Total unkeyed range-sibling (`after` / `before`) edges.
    pub unkeyed_sibling_edges: Count,
    /// Total automatically keyed (`EdgeKey::Equal`) range-sibling edges.
    pub keyed_sibling_edges: Count,
    /// Total lexical token edges (`has token`, `prev`, `next`, `leading`, etc.).
    pub token_edges: Count,
    /// Total `where` conditions reading semantic, binding, scope, or qualified facts.
    pub semantic_conditions: Count,
    /// Total `where` conditions reading control-flow (`Flow*`) properties.
    pub flow_conditions: Count,
    /// Total `where` conditions using window aggregates (`Maximum`, `DistinctCount`).
    pub window_conditions: Count,
    /// Total parenthesized `where (... or ...)` disjunction groups.
    pub or_groups: Count,
    /// Total regex predicates (`matches` / `excludes`) across structural tests and conditions.
    pub regex_predicates: Count,
}

impl PlanProfile {
    /// Create a zeroed static plan profile.
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            clauses: Count::ZERO,
            token_root_clauses: Count::ZERO,
            descendant_edges: Count::ZERO,
            ancestor_edges: Count::ZERO,
            unkeyed_sibling_edges: Count::ZERO,
            keyed_sibling_edges: Count::ZERO,
            token_edges: Count::ZERO,
            semantic_conditions: Count::ZERO,
            flow_conditions: Count::ZERO,
            window_conditions: Count::ZERO,
            or_groups: Count::ZERO,
            regex_predicates: Count::ZERO,
        }
    }
}

/// Bound comparison operator.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Comparison {
    /// Equality.
    Equal,
    /// Inequality.
    Unequal,
    /// Less than.
    Less,
    /// Less or equal.
    AtMost,
    /// Greater than.
    Greater,
    /// Greater or equal.
    AtLeast,
    /// Regex search.
    Matches,
    /// Regex exclusion.
    Excludes,
    /// Exact byte-set membership.
    In,
    /// Negated exact byte-set membership.
    NotIn,
    /// Exact byte prefix match.
    StartsWith,
    /// Negated exact byte prefix match.
    NotStartsWith,
    /// Exact byte suffix match.
    EndsWith,
    /// Negated exact byte suffix match.
    NotEndsWith,
    /// Wildcard glob match (`*`, `**`, `?`, `{a,b}`).
    Glob,
    /// Negated wildcard glob match.
    NotGlob,
}

/// Comparison with both operands resolved before opening a file.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MatchCondition {
    /// Left operand.
    pub left: MatchValue,
    /// Comparison.
    pub comparison: Comparison,
    /// Right operand.
    pub right: MatchValue,
}

impl Drop for StructuralMatch {
    fn drop(&mut self) {
        lifecycle::drop_structural_match(self);
    }
}

impl Drop for MatchValue {
    fn drop(&mut self) {
        lifecycle::drop_match_value(self);
    }
}

impl Drop for Series {
    fn drop(&mut self) {
        lifecycle::drop_series(self);
    }
}
