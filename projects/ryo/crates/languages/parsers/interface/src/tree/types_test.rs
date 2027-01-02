//! Flat-tree structural/span invariant validators (`feature = "testing"`) and unit proofs.

use super::errors::{InvariantError, SiblingPosition};
#[cfg(test)]
use super::errors::ParseError;
#[cfg(test)]
use super::schema::{NO_NODE, NODE_INDEX_ROOT, SOURCE_OFFSET_ZERO};
use super::schema::{DEFAULT_WALK_STACK_CAPACITY, NodeIndex, SourceOffset};
#[cfg(test)]
use super::types::{
    BufferCapacity, BuilderCapacity, ByteOffset, FlatNode, FlatNodeParts, LeafClass, SiblingLink,
};
use super::types::{FlatTree, NodeCount, ParserSource, SourceSpan};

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

/// Active ancestor frame maintained during iterative flat-tree invariant validation.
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

impl ValidationFrame {
    /// Validate a direct child against this enclosing parent frame.
    fn check_child(
        &self,
        child_index: NodeIndex,
        child_end: NodeIndex,
        child_span: SourceSpan,
        child_position: SiblingPosition,
    ) -> Result<PreviousSibling, InvariantError> {
        if child_end > self.subtree_end {
            return Err(InvariantError::ChildEscapesParentSubtree {
                parent: u32::from(self.index),
                child: u32::from(child_index),
                parent_end: u32::from(self.subtree_end),
                child_end: u32::from(child_end),
            });
        }
        if child_span.start < self.span.start || child_span.end > self.span.end {
            return Err(InvariantError::ChildEscapesParentSpan {
                parent: u32::from(self.index),
                child: u32::from(child_index),
                parent_start: u32::from(self.span.start),
                parent_end: u32::from(self.span.end),
                child_start: u32::from(child_span.start),
                child_end: u32::from(child_span.end),
            });
        }
        if let PreviousSibling::Seen { index, end } = self.prev_child
            && end > child_span.start
        {
            return Err(InvariantError::NonMonotonicSiblingSpan {
                previous: u32::from(index),
                next: u32::from(child_index),
                previous_end: u32::from(end),
                next_start: u32::from(child_span.start),
            });
        }
        let is_first = matches!(self.prev_child, PreviousSibling::None);
        let is_last = child_end == self.subtree_end;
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
}

/// Preceding span start tracked during monotonic auxiliary-span verification.
#[derive(Clone, Copy)]
enum PreviousSpanStart {
    /// No auxiliary span has been inspected yet.
    None,
    /// Start offset of the immediately preceding span.
    Seen(SourceOffset),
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

/// Validate every structural, UTF-8 boundary, containment, monotonicity, and sibling-link
/// invariant of `tree` against `source` in strictly iterative O(N) time and O(1) call stack.
///
/// # Errors
/// Returns the first [`InvariantError`] violated by `tree`.
pub fn validate_flat_tree<K, F>(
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
        if let Some(mut parent) = frames.pop() {
            let next_prev = parent.check_child(index, subtree_end, span, node.sibling_position)?;
            parent.prev_child = next_prev;
            frames.push(parent);
        }
        if subtree_end_usize > min_end {
            frames.push(ValidationFrame {
                index,
                subtree_end,
                subtree_end_count,
                span,
                prev_child: PreviousSibling::None,
            });
        }
        raw_idx = min_end;
    }
    Ok(())
}

/// Validate that every span in `spans` is monotonic by start offset, non-inverted, within
/// source bounds, and aligned on UTF-8 character boundaries.
///
/// # Errors
/// Returns the first [`InvariantError`] violated by `spans`.
pub fn validate_monotonic_spans(
    source: ParserSource<'_>,
    spans: impl IntoIterator<Item = SourceSpan>,
) -> Result<(), InvariantError> {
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
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum SampleKind {
    Root,
    Atom,
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum SampleField {
    None,
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
enum WideKind {
    Doc,
}

#[test]
fn flat_node_size_succeeds_at_sixteen_bytes() {
    let wide = FlatNode::from(FlatNodeParts {
        kind: WideKind::Doc,
        field: SampleField::None,
        span: SourceSpan {
            start: SOURCE_OFFSET_ZERO,
            end: SOURCE_OFFSET_ZERO,
        },
        subtree_end: NODE_INDEX_ROOT,
        sibling_position: SiblingPosition::Only,
    });
    assert_eq!(wide.kind, WideKind::Doc);
    assert_eq!(wide.field, SampleField::None);
    assert_eq!(
        size_of::<FlatNode<SampleKind, SampleField>>(),
        16_usize,
        "1-byte Kind + 1-byte Field FlatNode must pack into 16 bytes"
    );
    assert_eq!(
        size_of::<FlatNode<WideKind, SampleField>>(),
        16_usize,
        "2-byte Kind + 1-byte Field FlatNode must still pack into 16 bytes"
    );
}

#[test]
fn checked_conversions_and_validators_round_trip() {
    let offset = SourceOffset::from(42_u32);
    assert_eq!(u32::from(offset), 42_u32);
    assert_eq!(usize::from(ByteOffset::from(42_usize)), 42_usize);

    assert_eq!(u32::from(SiblingLink::None), NO_NODE);
    assert_eq!(SiblingLink::from(NO_NODE), SiblingLink::None);
    let link = SiblingLink::from(NODE_INDEX_ROOT);
    assert_eq!(
        SiblingLink::from(u32::from(link)),
        SiblingLink::Node(NODE_INDEX_ROOT)
    );

    let nodes = [
        FlatNode::from(FlatNodeParts {
            kind: SampleKind::Root,
            field: SampleField::None,
            span: SourceSpan {
                start: SOURCE_OFFSET_ZERO,
                end: SourceOffset::from(1_u32),
            },
            subtree_end: NodeIndex::try_from(2_u32).expect("idx"),
            sibling_position: SiblingPosition::Only,
        }),
        FlatNode::from(FlatNodeParts {
            kind: SampleKind::Atom,
            field: SampleField::None,
            span: SourceSpan {
                start: SOURCE_OFFSET_ZERO,
                end: SourceOffset::from(1_u32),
            },
            subtree_end: NodeIndex::try_from(2_u32).expect("idx"),
            sibling_position: SiblingPosition::Only,
        }),
    ];
    let tree = FlatTree::from(nodes.as_slice());
    assert_eq!(validate_flat_tree(tree, ParserSource::from("a")), Ok(()));
    assert_eq!(usize::from(NodeCount::from(2_usize)), 2_usize);
    assert_eq!(usize::from(BufferCapacity::from(8_usize)), 8_usize);
    let caps = BuilderCapacity {
        nodes: BufferCapacity::from(8_usize),
        frames: BufferCapacity::from(4_usize),
    };
    assert_eq!(caps.nodes, BufferCapacity::from(8_usize));
    assert_eq!(caps.frames, BufferCapacity::from(4_usize));
    assert_eq!(<&str>::from(ParserSource::from("a")), "a");
    assert_ne!(LeafClass::Branch, LeafClass::Leaf);
    assert_eq!(
        ParseError::from(InvariantError::EmptyTree),
        ParseError::InvalidTree(InvariantError::EmptyTree)
    );

    let empty: [FlatNode<SampleKind, SampleField>; 0] = [];
    assert_eq!(
        validate_flat_tree(FlatTree::from(empty.as_slice()), ParserSource::from("")),
        Err(InvariantError::EmptyTree)
    );
    let bad_root = [FlatNode::from(FlatNodeParts {
        kind: SampleKind::Root,
        field: SampleField::None,
        span: SourceSpan {
            start: SOURCE_OFFSET_ZERO,
            end: SourceOffset::from(1_u32),
        },
        subtree_end: NodeIndex::try_from(2_u32).expect("idx"),
        sibling_position: SiblingPosition::Only,
    })];
    assert_eq!(
        validate_flat_tree(FlatTree::from(bad_root.as_slice()), ParserSource::from("a")),
        Err(InvariantError::RootSubtreeMismatch {
            expected_end: 1_u32,
            actual_end: 2_u32,
        })
    );
    assert_eq!(
        validate_monotonic_spans(
            ParserSource::from("abcd"),
            [
                SourceSpan {
                    start: SourceOffset::from(2_u32),
                    end: SourceOffset::from(3_u32),
                },
                SourceSpan {
                    start: SourceOffset::from(1_u32),
                    end: SourceOffset::from(2_u32),
                },
            ],
        ),
        Err(InvariantError::NonMonotonicSiblingSpan {
            previous: 0_u32,
            next: 1_u32,
            previous_end: 2_u32,
            next_start: 1_u32,
        })
    );
}
