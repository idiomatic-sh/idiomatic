//! Wire representation for source-ordered parser callbacks.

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
    /// Number of non-trivia siblings before this element.
    pub significant: u32,
    /// Original byte offset in the borrowed source.
    pub start: u32,
}
