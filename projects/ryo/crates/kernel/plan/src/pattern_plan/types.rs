//! Typed, file-local shapes with provider positions substituted for words.
use ryo_relations::cells::types::Integer;
use ryo_relations::description::types::{SuppressionKind, SyntaxProperty};

use ryo_ryoql::pattern::types::PathQuery;
use ryo_ryoql::pattern::types::PatternError;
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::{FieldCode, KindBits};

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
    /// Secondary binding required by a condition or composite span.
    Operand(Count),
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
}

/// Zero or more iterations of one named wrapper.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Wrapper {
    /// Wrapper kind.
    pub kind: KindBits,
    /// Forwarding role.
    pub field: FieldCode,
}

/// Repeated transitions between this node and a child.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum EdgePath {
    /// One edge.
    Direct,
    /// Follow the indicated role through zero or more wrappers.
    Through(Wrapper),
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
}

/// One first-class structural plan node.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct StructuralMatch {
    /// Element category bound by this state.
    pub element: MatchElement,
    /// Allowed provider kinds.
    pub kinds: Vec<KindBits>,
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
        /// Rule identifier to match in the list.
        rule: WordText,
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
    /// Include both endpoints.
    Span(Count),
    /// Begin at the start of the first line, end at the second binding.
    FromLine(Count),
    /// Include the line terminator after the second binding.
    ThroughLine(Count),
    /// Exclude both endpoints.
    Gap(Count),
    /// Use the witness identity while retaining the projected span.
    Keyed(Count),
    /// Half-open projection using the `LineUntil` boundary.
    LineUntil(Count),
    /// Half-open projection using the Since boundary.
    Since(Count),
    /// Half-open projection using the Until boundary.
    Until(Count),
}

/// A scalar derived from a captured range.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MatchProperty {
    /// Candidate-local provider fact.
    Fact(SyntaxProperty),
    /// Logical file name.
    File,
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
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Series {
    /// Source start of a binding in each row.
    Start(Count),
    /// One numeric fact per row.
    Column(Count, SyntaxProperty),
    /// Row-wise subtraction.
    Difference(Box<Self>, Box<Self>),
    /// Maximum in preceding rows by ascending key. The first row seeds itself.
    PriorMax(Box<Self>, Box<Self>),
}

/// Typed scalar expression over a candidate.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum MatchValue {
    /// A predicate whose kinds belong to this grammar.
    Path(PathQuery),
    /// Constant bytes.
    Bytes(WordText),
    /// Exact set of constant byte spellings (`["a", "b"]`).
    ByteSet(Vec<WordText>),
    /// Constant signed integer.
    Number(Integer),
    /// Indexed capture.
    Read(Count, MatchProperty),
    /// Text between ordered captures.
    Between(Count, Count),
    /// Remove one exact prefix.
    StripPrefix(Box<Self>, WordText),
    /// Remove an exact suffix.
    StripSuffix(Box<Self>, WordText),
    /// Unicode character count (or byte length for non-UTF-8) of a text expression.
    CharLen(Box<Self>),
    /// Significant bits of an unsigned string in the supplied radix.
    BitLength(Box<Self>, Box<Self>),
    /// Largest value across witnesses for a projected binding.
    Maximum(Series),
    /// Number of distinct numeric values across correlated witnesses.
    DistinctCount(Series),
    /// Whether two columns contain the same distinct source spellings.
    SameSet(Count, Count),
    /// Checked sum.
    Add(Box<Self>, Box<Self>),
    /// Checked difference.
    Subtract(Box<Self>, Box<Self>),
}

/// Static RyoQL construct cost profile emitted for every lowered `MatchPlan` (`EXPLAIN`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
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
    /// Total `where` conditions using window aggregates (`Maximum`, `DistinctCount`, `SameSet`).
    pub window_conditions: Count,
    /// Total parenthesized `where (... or ...)` disjunction groups.
    pub or_groups: Count,
    /// Total regex predicates (`matches` / `excludes`) across structural tests and conditions.
    pub regex_predicates: Count,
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
