//! Structural patterns retain scope and cardinality instead of relation names.
use crate::query_tokens::types::{ByteOffset, QueryText, WordText};
use ryo_relations::cells::types::Integer;
use ryo_table::table::types::Count;
use std::collections::BTreeMap;

/// The source of an element's bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ElementClass {
    /// A grammar production.
    Node,
    /// A lexical leaf.
    Token,
    /// A union of grammar nodes and lexical leaves.
    Element,
}

/// Selection at the end of an edge's scope.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quantifier {
    /// At least one witness.
    Exists,
    /// No witnesses.
    Absent,
    /// Exactly this many witnesses.
    Count(Integer),
    /// More than this many witnesses.
    MoreThan(Integer),
    /// First witness in source order.
    First,
    /// Last witness in source order.
    Last,
}

/// Literal value compared against a node-local syntax property inside an inline `where`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InlineFactValue {
    /// Constant UTF-8 text spelling.
    Bytes(WordText),
    /// Exact set of UTF-8 text spellings (`["a", "b"]`).
    ByteSet(Vec<WordText>),
    /// Constant signed integer.
    Number(Integer),
}

/// A property of the current capture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NodeProperty {
    /// Regular expression on the original byte range.
    Matches(WordText),
    /// Reject a matching byte range.
    Excludes(WordText),
    /// Project the first group of each non-overlapping match.
    Capture(WordText),
    /// Provider operator or exact operator spelling.
    Op(WordText),
    /// Operator matches one of these exact spellings.
    OpIn(Vec<WordText>),
    /// Operator excludes all of these exact spellings.
    OpNotIn(Vec<WordText>),
    /// Exact source bytes.
    Source(WordText),
    /// Exact source bytes match one of these literals.
    SourceIn(Vec<WordText>),
    /// Exact source bytes exclude all of these literals.
    SourceNotIn(Vec<WordText>),
    /// Source bytes start with this exact prefix.
    StartsWith(WordText),
    /// Source bytes do not start with this exact prefix.
    NotStartsWith(WordText),
    /// Source bytes end with this exact suffix.
    EndsWith(WordText),
    /// Source bytes do not end with this exact suffix.
    NotEndsWith(WordText),
    /// Exact token bytes.
    Text(WordText),
    /// One-based line number.
    StartLine(Integer),
    /// Only indentation may precede this element on its line.
    LineHead,
    /// Inline typed syntax-property predicate (`x.qualified_name = "..."`, `x.binding_reads = 0`).
    Fact {
        /// Property name resolved by the planner.
        property: WordText,
        /// Comparison spelling (`=`, `!=`, `<`, `<=`, `>`, `>=`, `in`, `not in`).
        operator: WordText,
        /// Literal value compared against the property.
        value: InlineFactValue,
    },
}

/// Named step through a wrapper.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrapperStep {
    /// Wrapper production.
    pub kind: WordText,
    /// Field followed on each iteration.
    pub field: WordText,
}

/// One navigation from the enclosing node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PatternAxis {
    /// Named direct child.
    Field(WordText),
    /// Any direct child.
    Has,
    /// Proper descendant.
    Contains,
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

/// Names can be supplied or left anonymous at any pattern depth.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaptureName {
    /// No name exported from this position.
    Anonymous,
    /// Written binding.
    Named(WordText),
}

/// Selection of a named wrapper path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PatternPath {
    /// No intervening productions.
    Direct,
    /// Repeat the selected wrapper.
    Through(WordText),
    /// Bound descent at any of these productions.
    Outside(Vec<WordText>),
}

/// Source of the kind alternatives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PatternHead {
    /// Direct list of grammar alternatives.
    Kinds(Vec<WordText>),
    /// All kinds of the selected class except these.
    Except(Vec<WordText>),
    /// Shared declaration.
    Reference(WordText),
}

/// Whether emission invokes a separate policy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WrittenSuppression {
    /// Emit immediately.
    Unconditional,
    /// Consult the named policy first.
    Call(SuppressionCall),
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

/// A correlated subpattern.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PatternEdge {
    /// Navigation from the enclosing node.
    pub axis: PatternAxis,
    /// Optional named wrapper path.
    pub through: PatternPath,
    /// Reduction performed once per parent.
    pub seal: Quantifier,
    /// Required nested pattern.
    pub target: WrittenPattern,
}

/// Production alternatives share one set of child constraints.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrittenPattern {
    /// Optional name of this capture.
    pub bind: CaptureName,
    /// Reference to a shared definition, in place of a kind list.
    pub head: PatternHead,
    /// Grammar or lexical vocabulary.
    pub class: ElementClass,
    /// Restrictions on the current binding.
    pub properties: Vec<NodeProperty>,
    /// Nested correlated scopes.
    pub edges: Vec<PatternEdge>,
}

/// Suppression is a demand on a successful binding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SuppressionCall {
    /// Pack policy.
    pub name: WordText,
    /// Parameter supplied to the policy.
    pub argument: WordText,
    /// Optional binding whose scope owns the diagnostic.
    pub owner: CaptureName,
}

/// First-class structural rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchRule {
    /// Lexically scoped pattern definitions.
    pub patterns: Vec<PatternDefinition>,
    /// Lexically scoped wrapper steps.
    pub steps: Vec<StepDefinition>,
    /// First required match and projection.
    pub first: WrittenClause,
    /// Further disjuncts with independent binding scopes.
    pub alternatives: Vec<WrittenClause>,
}

/// Parenthesized disjunction in `where` (`(a or (b and c))`), where each branch is a conjunction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrittenOrBranches(pub Vec<Vec<WrittenComparison>>);

/// A single structural match and projection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrittenClause {
    /// Structural root.
    pub root: WrittenPattern,
    /// Output binding.
    pub emit: WordText,
    /// Endpoint of a composite range.
    pub extent: WrittenExtent,
    /// Conditions evaluated after the complete match.
    pub conditions: Vec<WrittenComparison>,
    /// Disjunctive `where` groups (`(branch1 or branch2)`).
    pub or_groups: Vec<WrittenOrBranches>,
    /// Optional per-emission demand.
    pub suppression: WrittenSuppression,
}

/// A reusable structural definition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PatternDefinition {
    /// Name in this module.
    pub name: WordText,
    /// Definition body.
    pub body: WrittenPattern,
}

/// A reusable wrapper step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepDefinition {
    /// Name in this module.
    pub name: WordText,
    /// Wrapper shape.
    pub body: WrapperStep,
}

/// Closed catalog of standalone pattern and step declarations.
#[derive(Clone, Debug, Default)]
pub struct PatternLibrary(pub BTreeMap<WordText, QueryText>);

/// Location of a structural grammar error in its own document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PatternError {
    /// Byte offset in the rule.
    Rule(ByteOffset),
    /// Module identifier and byte offset in its declaration.
    Module(WordText, ByteOffset),
}

/// Position of the other endpoint relative to the first projected capture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WrittenExtent {
    /// Remove projected ranges present in this arm from the rule output.
    Exclude(CaptureName),
    /// Remove inclusive-hull projected ranges spanning through the other binding.
    ExcludeSpan(WordText),
    /// Earliest surviving range per source identity.
    First,
    /// One original range.
    Single,
    /// Inclusive hull through the other binding.
    Span(WordText),
    /// Begin at the start of the first line, end at the second binding.
    FromLine(WordText),
    /// Include the line terminator after the second binding.
    ThroughLine(WordText),
    /// Bytes separating this binding from the next.
    Gap(WordText),
    /// Emit one finding per distinct witness at this interval.
    Keyed(WordText),
    /// Half-open projection using the `LineUntil` boundary.
    LineUntil(WordText),
    /// Half-open projection using the Since boundary.
    Since(WordText),
    /// Half-open projection using the Until boundary.
    Until(WordText),
}

/// Scalar expression evaluated on one surviving set of bindings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WrittenValue {
    /// Path predicate on a region.
    Path(PathQuery),
    /// Source literal.
    Bytes(WordText),
    /// Exact set of source literals (`["a", "b"]`).
    ByteSet(Vec<WordText>),
    /// Signed integral constant.
    Number(Integer),
    /// Named property of a binding.
    Property(WordText, WordText),
    /// Function with scalar arguments.
    Call(WordText, Vec<WrittenValue>),
    /// Integer addition.
    Add(Box<Self>, Box<Self>),
    /// Integer subtraction.
    Subtract(Box<Self>, Box<Self>),
}

/// Comparison between two expressions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrittenComparison {
    /// First operand.
    pub left: WrittenValue,
    /// Written comparison.
    pub operator: WordText,
    /// Second operand.
    pub right: WrittenValue,
}
/// Reachability predicates evaluated on a captured graph region.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum PathQuery {
    /// A terminal block has no value-producing or exceptional exit.
    Void,
    /// Reach a selected node without an intervening witness.
    Before(Vec<WordText>, WordText, WordText),
    /// Test the distribution of instruction witnesses over paths.
    Count(OccurrenceTest, Vec<InstructionSelector>),
}

/// Select paths by the number of occurrences of an instruction shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OccurrenceTest {
    /// No path establishes the witness, or a normal path misses it.
    Missing,
    /// One path can observe the witness twice.
    Repeated,
    /// Project the witnesses in reachable instructions.
    Present,
    /// No matching instruction is reachable.
    Absent,
}

/// Which matching leaves an instruction contributes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WitnessSelection {
    /// Every matching leaf in evaluation order.
    All,
    /// A single explicitly requested zero-based position.
    At(Count),
}

/// A child chain, optionally constrained by an operator and a witness ordinal.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct InstructionSelector {
    /// Node kinds in root-to-leaf order.
    pub kinds: Vec<WordText>,
    /// Operator constraints on individual steps.
    pub operators: BTreeMap<Count, WordText>,
    /// Projection of matching leaves.
    pub selection: WitnessSelection,
}
