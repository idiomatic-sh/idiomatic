//! Strictly iterative O(N) pre-lend structural invariant validator for flat preorder trees.

use super::constants;
use super::errors::TreeInvariantError;
use super::schema::{DEFAULT_WALK_STACK_CAPACITY, NodeIndex, SourceOffset};
use super::types::{FlatNode, FlatTree, NodeCount, ParserSource, SiblingPosition, SourceSpan};

/// Preceding direct sibling summary tracked inside an active ancestor frame during validation.
#[derive(Clone, Copy)]
enum PreviousSibling {
    /// No direct child has been observed under this ancestor yet.
    None,
    /// Last direct child observed under this ancestor.
    Seen {
        /// Preorder index of the previous direct child.
        index: NodeIndex,
        /// Exclusive end offset of the previous direct child.
        end: SourceOffset,
    },
}

/// Active ancestor frame maintained by [`validate_flat_tree`].
#[derive(Clone, Copy)]
struct ValidationFrame {
    /// Preorder index of the ancestor node.
    index: NodeIndex,
    /// Exclusive preorder `subtree_end` index of the ancestor.
    subtree_end: NodeIndex,
    /// Exclusive preorder `subtree_end` count widened for O(1) comparison.
    subtree_end_count: NodeCount,
    /// Source span of the ancestor.
    span: SourceSpan,
    /// Most recent direct child observed under this ancestor.
    prev_child: PreviousSibling,
}

/// Validate a single node's span against UTF-8 source bounds.
fn validate_node_span(
    index: NodeIndex,
    span: SourceSpan,
    source: ParserSource<'_>,
    source_len: SourceOffset,
) -> Result<(), TreeInvariantError> {
    let idx_raw = u32::from(index);
    let source_text = source.as_ref();
    if span.start > span.end {
        return Err(TreeInvariantError::InvertedSpan {
            index: idx_raw,
            start: u32::from(span.start),
            end: u32::from(span.end),
        });
    }
    if span.end > source_len {
        return Err(TreeInvariantError::SpanOutOfSourceBounds {
            index: idx_raw,
            end: u32::from(span.end),
            source_len: u32::from(source_len),
        });
    }
    let Ok(start_pos) = constants::offset_to_usize(span.start) else {
        return Err(TreeInvariantError::NonUtf8Boundary {
            index: idx_raw,
            offset: u32::from(span.start),
        });
    };
    let Ok(end_pos) = constants::offset_to_usize(span.end) else {
        return Err(TreeInvariantError::NonUtf8Boundary {
            index: idx_raw,
            offset: u32::from(span.end),
        });
    };
    if !source_text.is_char_boundary(start_pos) {
        return Err(TreeInvariantError::NonUtf8Boundary {
            index: idx_raw,
            offset: u32::from(span.start),
        });
    }
    if !source_text.is_char_boundary(end_pos) {
        return Err(TreeInvariantError::NonUtf8Boundary {
            index: idx_raw,
            offset: u32::from(span.end),
        });
    }
    Ok(())
}

/// Expected [`SiblingPosition`] for a direct child given its predecessor and parent subtree end.
fn expected_sibling_position(
    prev_child: PreviousSibling,
    child_end: NodeIndex,
    parent_end: NodeIndex,
) -> SiblingPosition {
    let is_first = matches!(prev_child, PreviousSibling::None);
    let is_last = child_end == parent_end;
    match (is_first, is_last) {
        (true, true) => SiblingPosition::Only,
        (true, false) => SiblingPosition::First,
        (false, true) => SiblingPosition::Last,
        (false, false) => SiblingPosition::Middle,
    }
}

/// Validate a direct child against its enclosing parent frame (subtree bounds, span containment,
/// monotonic sibling order, and exact [`SiblingPosition`]).
fn validate_child_against_parent(
    parent: ValidationFrame,
    child_index: NodeIndex,
    child_end: NodeIndex,
    child_span: SourceSpan,
    child_position: SiblingPosition,
) -> Result<PreviousSibling, TreeInvariantError> {
    if child_end > parent.subtree_end {
        return Err(TreeInvariantError::ChildEscapesParentSubtree {
            parent: u32::from(parent.index),
            child: u32::from(child_index),
            parent_end: u32::from(parent.subtree_end),
            child_end: u32::from(child_end),
        });
    }
    if child_span.start < parent.span.start || child_span.end > parent.span.end {
        return Err(TreeInvariantError::ChildEscapesParentSpan {
            parent: u32::from(parent.index),
            child: u32::from(child_index),
            parent_start: u32::from(parent.span.start),
            parent_end: u32::from(parent.span.end),
            child_start: u32::from(child_span.start),
            child_end: u32::from(child_span.end),
        });
    }
    if let PreviousSibling::Seen { index, end } = parent.prev_child
        && end > child_span.start
    {
        return Err(TreeInvariantError::NonMonotonicSiblingSpan {
            previous: u32::from(index),
            next: u32::from(child_index),
            previous_end: u32::from(end),
            next_start: u32::from(child_span.start),
        });
    }
    let expected = expected_sibling_position(parent.prev_child, child_end, parent.subtree_end);
    if child_position != expected {
        return Err(TreeInvariantError::InvalidSiblingPosition {
            index: u32::from(child_index),
            expected: constants::sibling_position_label(expected),
            actual: constants::sibling_position_label(child_position),
        });
    }
    Ok(PreviousSibling::Seen {
        index: child_index,
        end: child_span.end,
    })
}

/// Validate root-node bounds and sibling invariants before starting the linear scan.
fn validate_root<K, F>(
    root: FlatNode<K, F>,
    total_index: NodeIndex,
) -> Result<(), TreeInvariantError>
where
    K: Copy,
    F: Copy,
{
    if root.subtree_end() != total_index {
        return Err(TreeInvariantError::RootSubtreeMismatch {
            expected_end: u32::from(total_index),
            actual_end: u32::from(root.subtree_end()),
        });
    }
    if root.sibling_position() != SiblingPosition::Only {
        return Err(TreeInvariantError::RootHasSiblings {
            position: constants::sibling_position_label(root.sibling_position()),
        });
    }
    Ok(())
}

/// Validate every structural, UTF-8 boundary, containment, monotonicity, and sibling-link invariant
/// of a flat preorder tree in strictly iterative O(N) time and O(depth) heap stack (O(1) call stack).
///
/// # Errors
/// Returns the first [`TreeInvariantError`] encountered during linear preorder verification.
pub fn validate_flat_tree<K, F>(
    tree: FlatTree<'_, K, F>,
    source: ParserSource<'_>,
) -> Result<(), TreeInvariantError>
where
    K: Copy,
    F: Copy,
{
    let nodes = tree.as_slice();
    let Some(&root) = nodes.first() else {
        return Err(TreeInvariantError::EmptyTree);
    };
    let Ok(total_index) = NodeIndex::try_from(nodes.len()) else {
        return Err(TreeInvariantError::NodeCountOverflow { count: nodes.len() });
    };
    let source_text = source.as_ref();
    let Ok(source_len) = SourceOffset::try_from(source_text.len()) else {
        return Err(TreeInvariantError::SourceLengthOverflow {
            byte_len: source_text.len(),
        });
    };
    validate_root(root, total_index)?;

    let mut frames: Vec<ValidationFrame> = Vec::with_capacity(DEFAULT_WALK_STACK_CAPACITY);
    let mut raw_idx = 0_usize;
    while raw_idx < nodes.len() || !frames.is_empty() {
        if let Some(&top) = frames.last()
            && usize::from(top.subtree_end_count) <= raw_idx
        {
            if frames.pop().is_none() {
                break;
            }
            continue;
        }
        let Some(&node) = nodes.get(raw_idx) else {
            break;
        };
        let Ok(index) = NodeIndex::try_from(raw_idx) else {
            return Err(TreeInvariantError::NodeCountOverflow { count: nodes.len() });
        };
        let span = node.span();
        validate_node_span(index, span, source, source_len)?;

        let subtree_end = node.subtree_end();
        let Ok(subtree_end_usize) = constants::node_index_to_usize(subtree_end) else {
            return Err(TreeInvariantError::InvalidSubtreeEnd {
                index: u32::from(index),
                subtree_end: u32::from(subtree_end),
                node_count: nodes.len(),
            });
        };
        let Some(min_end) = raw_idx.checked_add(1_usize) else {
            return Err(TreeInvariantError::NodeCountOverflow { count: nodes.len() });
        };
        if subtree_end_usize < min_end || subtree_end_usize > nodes.len() {
            return Err(TreeInvariantError::InvalidSubtreeEnd {
                index: u32::from(index),
                subtree_end: u32::from(subtree_end),
                node_count: nodes.len(),
            });
        }
        if let Some(parent) = frames.last_mut() {
            let next_prev = validate_child_against_parent(
                *parent,
                index,
                subtree_end,
                span,
                node.sibling_position(),
            )?;
            parent.prev_child = next_prev;
        }
        if subtree_end_usize > min_end {
            frames.push(ValidationFrame {
                index,
                subtree_end,
                subtree_end_count: NodeCount::from(subtree_end_usize),
                span,
                prev_child: PreviousSibling::None,
            });
        }
        raw_idx = min_end;
    }
    Ok(())
}

/// Preceding span start tracked during monotonic auxiliary-span verification.
#[derive(Clone, Copy)]
enum PreviousSpanStart {
    /// No auxiliary span has been inspected yet.
    None,
    /// Start offset of the immediately preceding span.
    Seen(SourceOffset),
}

/// Validate that every span in `spans` is monotonic by start offset, non-inverted, within
/// `source` bounds, and aligned on UTF-8 character boundaries.
///
/// Suitable for validating comment spans, pragma/CPP directive spans, or any ordered auxiliary
/// span side-table produced alongside a [`FlatTree`].
///
/// # Errors
/// Returns the first [`TreeInvariantError`] discovered while scanning `spans`.
pub fn validate_monotonic_spans(
    spans: impl IntoIterator<Item = SourceSpan>,
    source: ParserSource<'_>,
) -> Result<(), TreeInvariantError> {
    let source_text = source.as_ref();
    let Ok(source_len) = SourceOffset::try_from(source_text.len()) else {
        return Err(TreeInvariantError::SourceLengthOverflow {
            byte_len: source_text.len(),
        });
    };
    let mut prev_start = PreviousSpanStart::None;
    for (idx, span) in spans.into_iter().enumerate() {
        let Ok(node_index) = NodeIndex::try_from(idx) else {
            return Err(TreeInvariantError::NodeCountOverflow {
                count: idx.saturating_add(1_usize),
            });
        };
        let raw_idx = u32::from(node_index);
        if let PreviousSpanStart::Seen(prev) = prev_start
            && span.start < prev
        {
            return Err(TreeInvariantError::NonMonotonicSiblingSpan {
                previous: raw_idx.saturating_sub(1_u32),
                next: raw_idx,
                previous_end: u32::from(prev),
                next_start: u32::from(span.start),
            });
        }
        validate_node_span(node_index, span, source, source_len)?;
        prev_start = PreviousSpanStart::Seen(span.start);
    }
    Ok(())
}
