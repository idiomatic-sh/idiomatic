//! Typed, file-local shapes with provider positions substituted for words.

use ryo_ryoql::pattern::types::PatternError;
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::{FieldCode, KindBits};

/// Structural compilation rejects unresolved names before any source opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PatternFault {
    /// Malformed source.
    Syntax(PatternError),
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

/// The one slot projected by a structural rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CaptureMode {
    /// The output is this node.
    Project,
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
    /// Later sibling.
    After,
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
    pub name: WordText,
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
    /// Demand attached to this emission only.
    pub suppression: EmissionPolicy,
}
