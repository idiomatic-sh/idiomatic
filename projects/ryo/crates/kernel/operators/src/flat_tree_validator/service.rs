//! Profiled strictly iterative O(N) flat-tree and monotonic auxiliary-span invariant validator.

use super::constants::{INLINE_STACK_CAPACITY, VALIDATE_SPANS_POINT, VALIDATE_TREE_POINT};
use super::interface::FlatTreeValidatorServicePort;
use super::types::{PreviousSibling, PreviousSpanStart, ValidationFrame};
use instrumentation::{Instruments, PointName};
use ryo_parser::flat_tree_validator::interface::FlatTreeValidatorServicePort as ParserFlatTreeValidatorServicePort;
use ryo_parser::tree::errors::{InvariantError, SiblingPosition};
use ryo_parser::tree::schema::{NODE_INDEX_ROOT, NodeIndex, SOURCE_OFFSET_ZERO, SourceOffset};
use ryo_parser::tree::types::{FlatTree, NodeCount, ParserSource, SourceSpan};

/// Validate a direct child against its enclosing parent validation frame.
fn check_frame_child(
    parent: &ValidationFrame,
    child_index: NodeIndex,
    child_end: NodeIndex,
    child_span: SourceSpan,
    child_position: SiblingPosition,
) -> Result<PreviousSibling, InvariantError> {
    if child_end > parent.subtree_end {
        return Err(InvariantError::ChildEscapesParentSubtree {
            parent: u32::from(parent.index),
            child: u32::from(child_index),
            parent_end: u32::from(parent.subtree_end),
            child_end: u32::from(child_end),
        });
    }
    if child_span.start < parent.span.start || child_span.end > parent.span.end {
        return Err(InvariantError::ChildEscapesParentSpan {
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
        return Err(InvariantError::NonMonotonicSiblingSpan {
            previous: u32::from(index),
            next: u32::from(child_index),
            previous_end: u32::from(end),
            next_start: u32::from(child_span.start),
        });
    }
    let is_first = matches!(parent.prev_child, PreviousSibling::None);
    let is_last = child_end == parent.subtree_end;
    let expected = match (is_first, is_last) {
        (true, true) => SiblingPosition::Only,
        (true, false) => SiblingPosition::First,
        (false, true) => SiblingPosition::Last,
        (false, false) => SiblingPosition::Middle,
    };
    if child_position != expected {
        return Err(InvariantError::InvalidSiblingPosition {
            index: u32::from(child_index),
            expected,
            actual: child_position,
        });
    }
    Ok(PreviousSibling::Seen {
        index: child_index,
        end: child_span.end,
    })
}

/// Validate `span` against UTF-8 source bounds.
fn validate_span(
    source: ParserSource<'_>,
    index: NodeIndex,
    span: SourceSpan,
    source_len: SourceOffset,
) -> Result<(), InvariantError> {
    let idx_raw = u32::from(index);
    let source_text = source.as_ref();
    if span.start > span.end {
        return Err(InvariantError::InvertedSpan {
            index: idx_raw,
            start: u32::from(span.start),
            end: u32::from(span.end),
        });
    }
    if span.end > source_len {
        return Err(InvariantError::SpanOutOfSourceBounds {
            index: idx_raw,
            end: u32::from(span.end),
            source_len: u32::from(source_len),
        });
    }
    let Ok(start_offset) = usize::try_from(u32::from(span.start)) else {
        return Err(InvariantError::NonUtf8Boundary {
            index: idx_raw,
            offset: u32::from(span.start),
        });
    };
    let Ok(end_offset) = usize::try_from(u32::from(span.end)) else {
        return Err(InvariantError::NonUtf8Boundary {
            index: idx_raw,
            offset: u32::from(span.end),
        });
    };
    if !source_text.is_char_boundary(start_offset) {
        return Err(InvariantError::NonUtf8Boundary {
            index: idx_raw,
            offset: u32::from(span.start),
        });
    }
    if !source_text.is_char_boundary(end_offset) {
        return Err(InvariantError::NonUtf8Boundary {
            index: idx_raw,
            offset: u32::from(span.end),
        });
    }
    Ok(())
}

/// Iterative O(N) flat-tree invariant verifier shared across local and parser port entrypoints.
fn validate_tree_impl<K, F>(
    tree: FlatTree<'_, K, F>,
    source: ParserSource<'_>,
) -> Result<(), InvariantError>
where
    K: Copy,
    F: Copy,
{
    let nodes = tree.nodes;
    let Some(&root) = nodes.first() else {
        return Err(InvariantError::EmptyTree);
    };
    let Ok(total_index) = NodeIndex::try_from(nodes.len()) else {
        return Err(InvariantError::NodeCountOverflow { count: nodes.len() });
    };
    let source_text = source.as_ref();
    let Ok(source_len) = SourceOffset::try_from(source_text.len()) else {
        return Err(InvariantError::SourceLengthOverflow {
            byte_len: source_text.len(),
        });
    };
    if root.subtree_end != total_index {
        return Err(InvariantError::RootSubtreeMismatch {
            expected_end: u32::from(total_index),
            actual_end: u32::from(root.subtree_end),
        });
    }
    if root.sibling_position != SiblingPosition::Only {
        return Err(InvariantError::RootHasSiblings {
            position: root.sibling_position,
        });
    }

    let empty_frame = ValidationFrame {
        index: NODE_INDEX_ROOT,
        subtree_end: NODE_INDEX_ROOT,
        subtree_end_count: NodeCount::from(0_usize),
        span: SourceSpan {
            start: SOURCE_OFFSET_ZERO,
            end: SOURCE_OFFSET_ZERO,
        },
        prev_child: PreviousSibling::None,
    };
    let mut inline_frames = [empty_frame; INLINE_STACK_CAPACITY];
    let mut inline_len = 0_usize;
    let mut overflow_frames: Vec<ValidationFrame> = Vec::with_capacity(0_usize);
    let mut raw_idx = 0_usize;
    while raw_idx < nodes.len() || inline_len > 0_usize || !overflow_frames.is_empty() {
        let top_frame = if let Some(&top) = overflow_frames.last() {
            Some(top)
        } else if inline_len > 0_usize {
            inline_frames.get(inline_len.saturating_sub(1_usize)).copied()
        } else {
            None
        };
        if let Some(top) = top_frame
            && usize::from(top.subtree_end_count) <= raw_idx
        {
            if overflow_frames.pop().is_none() {
                inline_len = inline_len.saturating_sub(1_usize);
            }
            continue;
        }
        let Some(&node) = nodes.get(raw_idx) else {
            break;
        };
        let Ok(index) = NodeIndex::try_from(raw_idx) else {
            return Err(InvariantError::NodeCountOverflow { count: nodes.len() });
        };
        let span = SourceSpan {
            start: node.start,
            end: node.end,
        };
        validate_span(source, index, span, source_len)?;

        let subtree_end = node.subtree_end;
        let Ok(subtree_end_usize) = usize::try_from(u32::from(subtree_end)) else {
            return Err(InvariantError::InvalidSubtreeEnd {
                index: u32::from(index),
                subtree_end: u32::from(subtree_end),
                node_count: nodes.len(),
            });
        };
        let subtree_end_count = NodeCount::from(subtree_end_usize);
        let Some(min_end) = raw_idx.checked_add(1_usize) else {
            return Err(InvariantError::NodeCountOverflow { count: nodes.len() });
        };
        if subtree_end_usize < min_end || subtree_end_usize > nodes.len() {
            return Err(InvariantError::InvalidSubtreeEnd {
                index: u32::from(index),
                subtree_end: u32::from(subtree_end),
                node_count: nodes.len(),
            });
        }
        if let Some(parent) = overflow_frames.last_mut() {
            parent.prev_child = check_frame_child(
                parent,
                index,
                subtree_end,
                span,
                node.sibling_position,
            )?;
        } else if inline_len > 0_usize
            && let Some(parent) = inline_frames.get_mut(inline_len.saturating_sub(1_usize))
        {
            parent.prev_child = check_frame_child(
                parent,
                index,
                subtree_end,
                span,
                node.sibling_position,
            )?;
        }
        if subtree_end_usize > min_end {
            let next_frame = ValidationFrame {
                index,
                subtree_end,
                subtree_end_count,
                span,
                prev_child: PreviousSibling::None,
            };
            if overflow_frames.is_empty()
                && let Some(slot) = inline_frames.get_mut(inline_len)
            {
                *slot = next_frame;
                inline_len = inline_len.saturating_add(1_usize);
            } else {
                if overflow_frames.is_empty() {
                    overflow_frames.reserve(INLINE_STACK_CAPACITY);
                }
                overflow_frames.push(next_frame);
            }
        }
        raw_idx = min_end;
    }
    Ok(())
}

/// Stateless profiled validator checking flat-tree structural, span, and UTF-8 invariants.
#[derive(Clone, Debug)]
pub(super) struct FlatTreeValidatorService<I> {
    /// Performance instrumentation sink recorded around validation calls.
    instruments: I,
}

impl<I: Instruments> FlatTreeValidatorService<I> {
    /// Bind `instruments` once for all validation calls on this service.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> ParserFlatTreeValidatorServicePort for FlatTreeValidatorService<I> {
    fn validate_flat_tree<K, F>(
        &self,
        tree: FlatTree<'_, K, F>,
        source: ParserSource<'_>,
    ) -> Result<(), InvariantError>
    where
        K: Copy,
        F: Copy,
    {
        self.instruments
            .measure(PointName::from(VALIDATE_TREE_POINT), || {
                validate_tree_impl(tree, source)
            })
    }

    fn validate_monotonic_spans(
        &self,
        source: ParserSource<'_>,
        spans: impl IntoIterator<Item = SourceSpan>,
    ) -> Result<(), InvariantError> {
        self.instruments
            .measure(PointName::from(VALIDATE_SPANS_POINT), || {
                let source_text = source.as_ref();
                let Ok(source_len) = SourceOffset::try_from(source_text.len()) else {
                    return Err(InvariantError::SourceLengthOverflow {
                        byte_len: source_text.len(),
                    });
                };
                let mut prev_start = PreviousSpanStart::None;
                for (idx, span) in spans.into_iter().enumerate() {
                    let Ok(node_index) = NodeIndex::try_from(idx) else {
                        return Err(InvariantError::NodeCountOverflow {
                            count: idx.saturating_add(1_usize),
                        });
                    };
                    let raw_idx = u32::from(node_index);
                    if let PreviousSpanStart::Seen(prev) = prev_start
                        && span.start < prev
                    {
                        return Err(InvariantError::NonMonotonicSiblingSpan {
                            previous: raw_idx.saturating_sub(1_u32),
                            next: raw_idx,
                            previous_end: u32::from(prev),
                            next_start: u32::from(span.start),
                        });
                    }
                    validate_span(source, node_index, span, source_len)?;
                    prev_start = PreviousSpanStart::Seen(span.start);
                }
                Ok(())
            })
    }
}

impl<I: Instruments> FlatTreeValidatorServicePort for FlatTreeValidatorService<I> {
    fn check_flat_tree<K, F>(
        &self,
        tree: FlatTree<'_, K, F>,
        source: ParserSource<'_>,
    ) -> Result<(), InvariantError>
    where
        K: Copy,
        F: Copy,
    {
        self.instruments
            .measure(PointName::from(VALIDATE_TREE_POINT), || {
                validate_tree_impl(tree, source)
            })
    }
}
