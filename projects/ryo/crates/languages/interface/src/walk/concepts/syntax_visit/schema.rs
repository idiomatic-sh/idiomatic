//! Wire representation for source-ordered parser callbacks.

/// Possible direct child kinds. Bit k mod 64 must be set for every child
/// of kind k, including tokens, trivia and transparent wrapper steps.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ChildKinds(pub u64);

/// A grammar element at its opening byte. The matching leave supplies its exclusive end.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SyntaxNode {
    /// File-local preorder position.
    pub id: u32,
    /// Index in the provider's kind vocabulary.
    pub kind: u32,
    /// Operator or modifier kind, or zero when absent.
    pub tag: u16,
    /// Incoming edge role, zero at the root.
    pub field: u32,
    /// Zero-based sibling position, zero at the root.
    pub ordinal: u32,
    /// Trivia can lead a sibling but cannot be a significant predecessor.
    pub significance: SiblingSignificance,
    /// Number of non-trivia siblings before this element.
    pub significant: u32,
    /// Original byte offset in the borrowed source.
    pub start: u32,
}

/// Engine decision at the start of a production.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VisitDecision {
    /// Supply the opening node, visit children and leave.
    Enter,
    /// Visit children and leave without an opening event.
    Descend,
    /// Advance the parent position and consume the subtree without callbacks.
    SkipSubtree,
}

/// Information required from a grammar production.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SyntaxDemand {
    /// Omit the computation.
    #[default]
    Skip,
    /// Resolve the requested metadata.
    Resolve,
}

/// Contribution to the significant sibling sequence.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SiblingSignificance {
    /// Whitespace or comment.
    Trivia,
    /// Counts towards sibling positions.
    Significant,
}
