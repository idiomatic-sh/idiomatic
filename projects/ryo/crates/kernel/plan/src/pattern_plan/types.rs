//! Typed, file-local shapes with provider positions substituted for words.
use ryo_relations::cells::types::Integer;
use ryo_relations::description::types::{SuppressionKind, SyntaxProperty};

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
    /// Any enclosing production.
    Ancestor,
    /// The current element follows a witness.
    After,
    /// The current element precedes a witness.
    Before,
    /// Immediately preceding sibling.
    Prev,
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EdgePath {
    /// One edge.
    Direct,
    /// Follow the indicated role through zero or more wrappers.
    Through(Wrapper),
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
    /// Nested shape.
    pub target: StructuralMatch,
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
    Tag(KindBits),
    /// Original source bytes.
    Source(WordText),
    /// One-based start line.
    Line(Count),
}

/// Input events selected by a compiled transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MatchElement {
    /// Grammar production.
    Node,
    /// Lexical leaf.
    Token,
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

/// Pack-defined suppression request.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PolicyRequest {
    /// Policy identifier.
    pub kind: SuppressionKind,
    /// Parameter retained for the first surviving candidate.
    pub argument: WordText,
}

/// Demand attached to a successful projection.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum EmissionPolicy {
    /// Publish the projection as it stands.
    Unconditional,
    /// Run a policy over the projected slot.
    Suppress(PolicyRequest),
}

/// A file-local match followed by candidate publication.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MatchPlan {
    /// Root matching shape.
    pub root: StructuralMatch,
    /// Projection of the bound ranges.
    pub extent: MatchExtent,
    /// Conjunction over successful bindings.
    pub conditions: Vec<MatchCondition>,
    /// Demand attached to this emission only.
    pub suppression: EmissionPolicy,
}

/// Output range relative to the primary binding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MatchExtent {
    /// Preserve the first binding unchanged.
    Single,
    /// Include both endpoints.
    Span(Count),
    /// Exclude both endpoints.
    Gap(Count),
}

/// A scalar derived from a captured range.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MatchProperty {
    /// Candidate-local provider fact.
    Fact(SyntaxProperty),
    /// Original source.
    Text,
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

/// Typed scalar expression over a candidate.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum MatchValue {
    /// Constant bytes.
    Bytes(WordText),
    /// Constant signed integer.
    Number(Integer),
    /// Indexed capture.
    Read(Count, MatchProperty),
    /// Text between ordered captures.
    Between(Count, Count),
    /// Remove one exact prefix.
    StripPrefix(Box<Self>, WordText),
    /// Checked sum.
    Add(Box<Self>, Box<Self>),
    /// Checked difference.
    Subtract(Box<Self>, Box<Self>),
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
