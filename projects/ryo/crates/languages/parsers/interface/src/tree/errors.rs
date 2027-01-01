//! Structured parse and flat-tree structural invariant error types.

use thiserror::Error;

/// Compact 1-byte direct-sibling boundary classification within a parent production.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum SiblingPosition {
    /// Sole direct child (neither preceding nor following sibling).
    Only,
    /// First of two or more direct children (has a following sibling, no preceding sibling).
    First,
    /// Interior direct child (has both preceding and following siblings).
    Middle,
    /// Last of two or more direct children (has a preceding sibling, no following sibling).
    Last,
}

/// Structural invariant violation detected during flat-tree validation or checked indexing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum InvariantError {
    /// Flat tree contains zero nodes (missing root production).
    #[error("flat tree is empty (missing root node)")]
    EmptyTree,
    /// Flat tree node count exceeds the maximum representable node index (`NO_NODE - 1`).
    #[error("flat tree node count {count} exceeds u32::MAX - 1")]
    NodeCountOverflow {
        /// Observed node count that overflowed compact 32-bit indexing.
        count: usize,
    },
    /// Source buffer length exceeds `u32::MAX` bytes.
    #[error("source byte length {byte_len} exceeds u32::MAX")]
    SourceLengthOverflow {
        /// Observed UTF-8 source byte length.
        byte_len: usize,
    },
    /// Root node at index `0` does not span the entire preorder node array.
    #[error("root subtree_end {actual_end} does not match node count {expected_end}")]
    RootSubtreeMismatch {
        /// Expected exclusive root subtree end equal to total node count.
        expected_end: u32,
        /// Actual `subtree_end` recorded on the root node.
        actual_end: u32,
    },
    /// Root node at index `0` claims a preceding or following sibling.
    #[error("root node cannot have siblings ({position:?})")]
    RootHasSiblings {
        /// Invalid sibling position recorded on the root node.
        position: SiblingPosition,
    },
    /// Requested node index lies at or beyond the flat node slice length.
    #[error("node index {index} is out of bounds for tree length {len}")]
    NodeOutOfBounds {
        /// Requested raw preorder node index.
        index: u32,
        /// Actual flat node slice length.
        len: usize,
    },
    /// Node source span has `start > end`.
    #[error("node {index} has inverted span {start}..{end}")]
    InvertedSpan {
        /// Preorder index of the malformed node.
        index: u32,
        /// Recorded inclusive start byte offset.
        start: u32,
        /// Recorded exclusive end byte offset.
        end: u32,
    },
    /// Node source span extends beyond the source buffer length.
    #[error("node {index} end offset {end} exceeds source length {source_len}")]
    SpanOutOfSourceBounds {
        /// Preorder index of the malformed node.
        index: u32,
        /// Recorded exclusive end byte offset.
        end: u32,
        /// Total UTF-8 source byte length.
        source_len: u32,
    },
    /// Node byte offset does not fall on a UTF-8 character boundary in the source text.
    #[error("node {index} offset {offset} is not a UTF-8 character boundary")]
    NonUtf8Boundary {
        /// Preorder index of the malformed node.
        index: u32,
        /// Offending byte offset.
        offset: u32,
    },
    /// Node `subtree_end` does not lie in `(index + 1)..=node_count`.
    #[error("node {index} has invalid subtree_end {subtree_end} for tree length {node_count}")]
    InvalidSubtreeEnd {
        /// Preorder index of the malformed node.
        index: u32,
        /// Recorded `subtree_end` index.
        subtree_end: u32,
        /// Total flat node count.
        node_count: usize,
    },
    /// Child `subtree_end` extends past its enclosing parent's `subtree_end`.
    #[error(
        "child {child} (subtree_end {child_end}) escapes parent {parent} (subtree_end {parent_end})"
    )]
    ChildEscapesParentSubtree {
        /// Preorder index of the enclosing parent node.
        parent: u32,
        /// Preorder index of the offending child node.
        child: u32,
        /// Parent's exclusive `subtree_end`.
        parent_end: u32,
        /// Child's exclusive `subtree_end`.
        child_end: u32,
    },
    /// Child source span is not contained within its enclosing parent's source span.
    #[error(
        "child {child} span {child_start}..{child_end} escapes parent {parent} span {parent_start}..{parent_end}"
    )]
    ChildEscapesParentSpan {
        /// Preorder index of the enclosing parent node.
        parent: u32,
        /// Preorder index of the offending child node.
        child: u32,
        /// Parent inclusive start byte offset.
        parent_start: u32,
        /// Parent exclusive end byte offset.
        parent_end: u32,
        /// Child inclusive start byte offset.
        child_start: u32,
        /// Child exclusive end byte offset.
        child_end: u32,
    },
    /// Consecutive direct siblings are out of source byte order (`previous_end > next_start`).
    #[error(
        "sibling {previous} ends at {previous_end} after next sibling {next} starts at {next_start}"
    )]
    NonMonotonicSiblingSpan {
        /// Preorder index of the preceding direct sibling.
        previous: u32,
        /// Preorder index of the following direct sibling.
        next: u32,
        /// Exclusive end offset of `previous`.
        previous_end: u32,
        /// Inclusive start offset of `next`.
        next_start: u32,
    },
    /// Node's recorded sibling position disagrees with its actual position among direct siblings.
    #[error("node {index} sibling position {actual:?} disagrees with expected {expected:?}")]
    InvalidSiblingPosition {
        /// Preorder index of the offending node.
        index: u32,
        /// Sibling position implied by preorder structure.
        expected: SiblingPosition,
        /// Sibling position stored on the node.
        actual: SiblingPosition,
    },
}

/// Structured failure returned by checked index/offset conversions, flat tree construction, or parsing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum ParseError {
    /// Input violated the language grammar at a UTF-8 byte span.
    #[error("syntax error at {start}..{end}: {message}")]
    Syntax {
        /// Valid UTF-8 inclusive start byte offset in the input.
        start: u32,
        /// Valid UTF-8 exclusive end byte offset in the input.
        end: u32,
        /// Short static diagnostic describing the syntax violation.
        message: &'static str,
    },
    /// Input byte length or byte offset exceeds `u32::MAX`.
    #[error("source byte offset {byte_len} exceeds u32::MAX")]
    SourceTooLarge {
        /// Byte offset or length that overflowed compact 32-bit offsets.
        byte_len: usize,
    },
    /// Node index reached or exceeded the `NO_NODE` sentinel (`u32::MAX`).
    #[error("node index {index} exceeds u32::MAX - 1")]
    NodeIndexOverflow {
        /// Node index that overflowed compact 32-bit indexing.
        index: usize,
    },
    /// `close_node` was called out of LIFO nesting order.
    #[error("unbalanced close_node: expected {expected}, got {actual}")]
    UnbalancedBuilderFrame {
        /// Expected innermost open node index.
        expected: u32,
        /// Node index supplied by the caller.
        actual: u32,
    },
    /// `finish` was called while open parent frames remained unclosed.
    #[error("{remaining} open builder frame(s) remain unclosed")]
    UnclosedBuilderFrames {
        /// Number of still-open parent frames.
        remaining: usize,
    },
    /// `finish` was called before any root node was pushed.
    #[error("flat tree builder produced zero nodes")]
    EmptyTree,
    /// Post-parse structural invariant check failed on the constructed flat tree.
    #[error("invalid flat tree: {0}")]
    InvalidTree(#[from] InvariantError),
}
