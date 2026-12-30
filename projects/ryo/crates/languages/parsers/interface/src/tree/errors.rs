//! Structured parse and flat-tree structural invariant error types.

use core::fmt::{Display, Formatter, Result as FmtResult};

/// Structural invariant violation detected by [`super::validation::validate_flat_tree`] or checked indexing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeInvariantError {
    /// Flat tree contains zero nodes (missing root production).
    EmptyTree,
    /// Flat tree node count exceeds the maximum representable node index (`NO_NODE - 1`).
    NodeCountOverflow {
        /// Observed node count that overflowed compact 32-bit indexing.
        count: usize,
    },
    /// Source buffer length exceeds `u32::MAX` bytes.
    SourceLengthOverflow {
        /// Observed UTF-8 source byte length.
        byte_len: usize,
    },
    /// Root node at index `0` does not span the entire preorder node array.
    RootSubtreeMismatch {
        /// Expected exclusive root subtree end equal to total node count.
        expected_end: u32,
        /// Actual `subtree_end` recorded on the root node.
        actual_end: u32,
    },
    /// Root node at index `0` claims a preceding or following sibling.
    RootHasSiblings {
        /// Human-readable label of the invalid sibling position recorded on the root node.
        position: &'static str,
    },
    /// Requested node index lies at or beyond the flat node slice length.
    NodeOutOfBounds {
        /// Requested raw preorder node index.
        index: u32,
        /// Actual flat node slice length.
        len: usize,
    },
    /// Node source span has `start > end`.
    InvertedSpan {
        /// Preorder index of the malformed node.
        index: u32,
        /// Recorded inclusive start byte offset.
        start: u32,
        /// Recorded exclusive end byte offset.
        end: u32,
    },
    /// Node source span extends beyond the source buffer length.
    SpanOutOfSourceBounds {
        /// Preorder index of the malformed node.
        index: u32,
        /// Recorded exclusive end byte offset.
        end: u32,
        /// Total UTF-8 source byte length.
        source_len: u32,
    },
    /// Node byte offset does not fall on a UTF-8 character boundary in the source text.
    NonUtf8Boundary {
        /// Preorder index of the malformed node.
        index: u32,
        /// Offending byte offset.
        offset: u32,
    },
    /// Node `subtree_end` does not lie in `(index + 1)..=node_count`.
    InvalidSubtreeEnd {
        /// Preorder index of the malformed node.
        index: u32,
        /// Recorded `subtree_end` index.
        subtree_end: u32,
        /// Total flat node count.
        node_count: usize,
    },
    /// Child `subtree_end` extends past its enclosing parent's `subtree_end`.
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
    InvalidSiblingPosition {
        /// Preorder index of the offending node.
        index: u32,
        /// Sibling position label implied by preorder structure.
        expected: &'static str,
        /// Sibling position label stored on the node.
        actual: &'static str,
    },
}

impl TreeInvariantError {
    /// Format span and containment invariant errors concisely.
    fn fmt_span_or_link(&self, formatter: &mut Formatter<'_>) -> FmtResult {
        match *self {
            Self::InvertedSpan { index, start, end } => {
                write!(formatter, "node {index} has inverted span {start}..{end}")
            }
            Self::SpanOutOfSourceBounds {
                index,
                end,
                source_len,
            } => write!(
                formatter,
                "node {index} end offset {end} exceeds source length {source_len}"
            ),
            Self::NonUtf8Boundary { index, offset } => write!(
                formatter,
                "node {index} offset {offset} is not a UTF-8 character boundary"
            ),
            Self::ChildEscapesParentSpan {
                parent,
                child,
                parent_start,
                parent_end,
                child_start,
                child_end,
            } => write!(
                formatter,
                "child {child} span {child_start}..{child_end} escapes parent {parent} span {parent_start}..{parent_end}"
            ),
            Self::NonMonotonicSiblingSpan {
                previous,
                next,
                previous_end,
                next_start,
            } => write!(
                formatter,
                "sibling {previous} ends at {previous_end} after next sibling {next} starts at {next_start}"
            ),
            Self::InvalidSiblingPosition {
                index,
                expected,
                actual,
            } => write!(
                formatter,
                "node {index} sibling position {actual} disagrees with expected {expected}"
            ),
            Self::EmptyTree
            | Self::NodeCountOverflow { .. }
            | Self::SourceLengthOverflow { .. }
            | Self::RootSubtreeMismatch { .. }
            | Self::RootHasSiblings { .. }
            | Self::NodeOutOfBounds { .. }
            | Self::InvalidSubtreeEnd { .. }
            | Self::ChildEscapesParentSubtree { .. } => Ok(()),
        }
    }
}

impl Display for TreeInvariantError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match *self {
            Self::EmptyTree => f.write_str("flat tree is empty (missing root node)"),
            Self::NodeCountOverflow { count } => {
                write!(f, "flat tree node count {count} exceeds u32::MAX - 1")
            }
            Self::SourceLengthOverflow { byte_len } => {
                write!(f, "source byte length {byte_len} exceeds u32::MAX")
            }
            Self::RootSubtreeMismatch {
                expected_end,
                actual_end,
            } => write!(
                f,
                "root subtree_end {actual_end} does not match node count {expected_end}"
            ),
            Self::RootHasSiblings { position } => {
                write!(f, "root node cannot have siblings ({position})")
            }
            Self::NodeOutOfBounds { index, len } => {
                write!(
                    f,
                    "node index {index} is out of bounds for tree length {len}"
                )
            }
            Self::InvalidSubtreeEnd {
                index,
                subtree_end,
                node_count,
            } => write!(
                f,
                "node {index} has invalid subtree_end {subtree_end} for tree length {node_count}"
            ),
            Self::ChildEscapesParentSubtree {
                parent,
                child,
                parent_end,
                child_end,
            } => write!(
                f,
                "child {child} (subtree_end {child_end}) escapes parent {parent} (subtree_end {parent_end})"
            ),
            Self::InvertedSpan { .. }
            | Self::SpanOutOfSourceBounds { .. }
            | Self::NonUtf8Boundary { .. }
            | Self::ChildEscapesParentSpan { .. }
            | Self::NonMonotonicSiblingSpan { .. }
            | Self::InvalidSiblingPosition { .. } => self.fmt_span_or_link(f),
        }
    }
}

/// Structured failure returned by checked index/offset conversions, flat tree construction, or parsing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseError {
    /// Input violated the language grammar at a UTF-8 byte span.
    Syntax {
        /// Valid UTF-8 inclusive start byte offset in the input.
        start: u32,
        /// Valid UTF-8 exclusive end byte offset in the input.
        end: u32,
        /// Short static diagnostic describing the syntax violation.
        message: &'static str,
    },
    /// Input byte length or byte offset exceeds `u32::MAX`.
    SourceTooLarge {
        /// Byte offset or length that overflowed compact 32-bit offsets.
        byte_len: usize,
    },
    /// Node index reached or exceeded the `NO_NODE` sentinel (`u32::MAX`).
    NodeIndexOverflow {
        /// Node index that overflowed compact 32-bit indexing.
        index: usize,
    },
    /// `FlatTreeBuilder::close_node` was called out of LIFO nesting order.
    UnbalancedBuilderFrame {
        /// Expected innermost open node index.
        expected: u32,
        /// Node index supplied by the caller.
        actual: u32,
    },
    /// `FlatTreeBuilder::finish` was called while open parent frames remained unclosed.
    UnclosedBuilderFrames {
        /// Number of still-open parent frames.
        remaining: usize,
    },
    /// `FlatTreeBuilder::finish` was called before any root node was pushed.
    EmptyTree,
    /// Post-parse structural invariant check failed on the constructed flat tree.
    InvalidTree(TreeInvariantError),
}

impl From<TreeInvariantError> for ParseError {
    fn from(error: TreeInvariantError) -> Self {
        Self::InvalidTree(error)
    }
}

impl Display for ParseError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match *self {
            Self::Syntax {
                start,
                end,
                message,
            } => write!(f, "syntax error at {start}..{end}: {message}"),
            Self::SourceTooLarge { byte_len } => {
                write!(f, "source byte offset {byte_len} exceeds u32::MAX")
            }
            Self::NodeIndexOverflow { index } => {
                write!(f, "node index {index} exceeds u32::MAX - 1")
            }
            Self::UnbalancedBuilderFrame { expected, actual } => {
                write!(
                    f,
                    "unbalanced close_node: expected {expected}, got {actual}"
                )
            }
            Self::UnclosedBuilderFrames { remaining } => {
                write!(f, "{remaining} open builder frame(s) remain unclosed")
            }
            Self::EmptyTree => f.write_str("flat tree builder produced zero nodes"),
            Self::InvalidTree(error) => write!(f, "invalid flat tree: {error}"),
        }
    }
}
