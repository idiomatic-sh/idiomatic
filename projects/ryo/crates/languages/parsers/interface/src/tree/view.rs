//! Pure immutable read operations and structural validation views for flat preorder trees.

use super::errors::{InvariantError, ParseError, SiblingPosition};
use super::schema::{DEFAULT_WALK_STACK_CAPACITY, NO_NODE, NodeIndex, SourceOffset};
use super::types::{
    BufferCapacity, ByteOffset, FlatNode, FlatTree, FlatTreeBuilder, LeafClass, NodeCount,
    OpenNodeHandle, ParserSource, SiblingLink, SiblingPresence, SourceSpan, ValidatedFlatTree,
};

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

impl NodeIndex {
    /// Preorder index `0`, always occupied by the root node of a valid flat tree.
    pub const ROOT: Self = Self(0_u32);

    /// Advance to the immediately following preorder index, failing loudly at `NO_NODE - 1`.
    ///
    /// # Errors
    /// Returns [`ParseError::NodeIndexOverflow`] when incrementing reaches [`NO_NODE`].
    #[inline]
    pub fn checked_next(&self) -> Result<Self, ParseError> {
        let Some(next) = self.0.checked_add(1_u32) else {
            return Err(ParseError::NodeIndexOverflow { index: usize::MAX });
        };
        if next == NO_NODE {
            let overflow: usize = match NO_NODE.try_into() {
                Ok(wide) => wide,
                Err(_) => usize::MAX,
            };
            return Err(ParseError::NodeIndexOverflow { index: overflow });
        }
        Ok(Self(next))
    }

    /// Widen this compact preorder index to a host-sized [`NodeCount`] without lossy fallbacks.
    ///
    /// # Errors
    /// Returns [`ParseError::NodeIndexOverflow`] if the index does not fit in `usize`.
    #[inline]
    pub fn to_count(&self) -> Result<NodeCount, ParseError> {
        match usize::try_from(self.0) {
            Ok(wide) => Ok(NodeCount(wide)),
            Err(_) => Err(ParseError::NodeIndexOverflow { index: usize::MAX }),
        }
    }
}

impl SourceOffset {
    /// Byte offset `0` at the beginning of a source buffer.
    pub const ZERO: Self = Self(0_u32);

    /// Widen this compact byte offset to a host-sized [`ByteOffset`] without lossy fallbacks.
    ///
    /// # Errors
    /// Returns [`ParseError::SourceTooLarge`] if the offset does not fit in `usize`.
    #[inline]
    pub fn to_byte_offset(&self) -> Result<ByteOffset, ParseError> {
        match usize::try_from(self.0) {
            Ok(wide) => Ok(ByteOffset(wide)),
            Err(_) => Err(ParseError::SourceTooLarge {
                byte_len: usize::MAX,
            }),
        }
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

impl ParserSource<'_> {
    /// Validate `span` against UTF-8 source bounds.
    ///
    /// # Errors
    /// Returns [`InvariantError`] when inverted, out of bounds, or not UTF-8 aligned.
    pub(crate) fn validate_span(
        &self,
        index: NodeIndex,
        span: SourceSpan,
        source_len: SourceOffset,
    ) -> Result<(), InvariantError> {
        let idx_raw = u32::from(index);
        let source_text = self.as_ref();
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
        let Ok(start_offset) = span.start.to_byte_offset() else {
            return Err(InvariantError::NonUtf8Boundary {
                index: idx_raw,
                offset: u32::from(span.start),
            });
        };
        let Ok(end_offset) = span.end.to_byte_offset() else {
            return Err(InvariantError::NonUtf8Boundary {
                index: idx_raw,
                offset: u32::from(span.end),
            });
        };
        if !source_text.is_char_boundary(usize::from(start_offset)) {
            return Err(InvariantError::NonUtf8Boundary {
                index: idx_raw,
                offset: u32::from(span.start),
            });
        }
        if !source_text.is_char_boundary(usize::from(end_offset)) {
            return Err(InvariantError::NonUtf8Boundary {
                index: idx_raw,
                offset: u32::from(span.end),
            });
        }
        Ok(())
    }

    /// Validate that every span in `spans` is monotonic by start offset, non-inverted, within
    /// source bounds, and aligned on UTF-8 character boundaries.
    ///
    /// # Errors
    /// Returns the first [`InvariantError`] discovered while scanning `spans`.
    pub fn validate_monotonic_spans(
        &self,
        spans: impl IntoIterator<Item = SourceSpan>,
    ) -> Result<(), InvariantError> {
        let source_text = self.as_ref();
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
            self.validate_span(node_index, span, source_len)?;
            prev_start = PreviousSpanStart::Seen(span.start);
        }
        Ok(())
    }
}

impl SiblingPosition {
    /// Whether this node has a preceding direct sibling.
    #[must_use = "returns whether a preceding direct sibling exists"]
    #[inline]
    pub const fn has_prev(&self) -> SiblingPresence {
        match *self {
            Self::Only | Self::First => SiblingPresence::Absent,
            Self::Middle | Self::Last => SiblingPresence::Present,
        }
    }

    /// Whether this node has a following direct sibling.
    #[must_use = "returns whether a following direct sibling exists"]
    #[inline]
    pub const fn has_next(&self) -> SiblingPresence {
        match *self {
            Self::Only | Self::Last => SiblingPresence::Absent,
            Self::First | Self::Middle => SiblingPresence::Present,
        }
    }
}

impl OpenNodeHandle {
    /// Preorder index of the opened branch node.
    #[must_use = "returns the preorder node index of the open handle"]
    #[inline]
    pub const fn index(&self) -> NodeIndex {
        self.index
    }
}

impl<K, F> FlatNode<K, F>
where
    K: Copy,
    F: Copy,
{
    /// Language-specific AST production kind.
    #[must_use = "returns the node production kind"]
    #[inline]
    pub const fn kind(&self) -> K {
        self.kind
    }

    /// Incoming structural field from the enclosing parent production.
    #[must_use = "returns the node incoming parent field"]
    #[inline]
    pub const fn field(&self) -> F {
        self.field
    }

    /// Inclusive UTF-8 start byte offset in source text.
    #[must_use = "returns the node inclusive start offset"]
    #[inline]
    pub const fn start(&self) -> SourceOffset {
        self.start
    }

    /// Exclusive UTF-8 end byte offset in source text.
    #[must_use = "returns the node exclusive end offset"]
    #[inline]
    pub const fn end(&self) -> SourceOffset {
        self.end
    }

    /// Half-open UTF-8 byte span `[start, end)` in source text.
    #[must_use = "returns the node source span"]
    #[inline]
    pub const fn span(&self) -> SourceSpan {
        SourceSpan {
            start: self.start,
            end: self.end,
        }
    }

    /// Exclusive preorder index marking the end of this node's subtree.
    #[must_use = "returns the exclusive subtree_end preorder index"]
    #[inline]
    pub const fn subtree_end(&self) -> NodeIndex {
        self.subtree_end
    }

    /// Precomputed direct-sibling boundary classification within the enclosing parent.
    #[must_use = "returns the direct-sibling boundary position"]
    #[inline]
    pub const fn sibling_position(&self) -> SiblingPosition {
        self.sibling_position
    }

    /// Classify whether this node is a leaf or branch at preorder `index` in O(1).
    #[must_use = "returns whether this node is a leaf or branch"]
    #[inline]
    pub fn leaf_class(&self, index: NodeIndex) -> LeafClass {
        match index.checked_next() {
            Ok(next) if self.subtree_end > next => LeafClass::Branch,
            Ok(_) | Err(_) => LeafClass::Leaf,
        }
    }

    /// O(1) first direct child link of this node at preorder `index`.
    #[must_use = "returns the first direct child link"]
    #[inline]
    pub fn first_child(&self, index: NodeIndex) -> SiblingLink {
        match index.checked_next() {
            Ok(next) if self.subtree_end > next => SiblingLink::Node(next),
            Ok(_) | Err(_) => SiblingLink::None,
        }
    }

    /// O(1) next direct sibling link of this node using precomputed [`SiblingPosition`].
    #[must_use = "returns the next direct sibling link"]
    #[inline]
    pub const fn next_sibling(&self) -> SiblingLink {
        match self.sibling_position.has_next() {
            SiblingPresence::Present => SiblingLink::Node(self.subtree_end),
            SiblingPresence::Absent => SiblingLink::None,
        }
    }
}

impl<'a, K, F> FlatTree<'a, K, F>
where
    K: Copy,
    F: Copy,
{
    /// Underlying contiguous slice of flat preorder nodes.
    #[must_use = "returns the underlying flat node slice"]
    #[inline]
    pub const fn as_slice(&self) -> &'a [FlatNode<K, F>] {
        self.nodes
    }

    /// Total number of nodes in the flat preorder tree.
    #[must_use = "returns the total node count in this flat tree"]
    #[inline]
    pub const fn node_count(&self) -> NodeCount {
        NodeCount(self.nodes.len())
    }

    /// Checked reference to the root node at preorder index `0`.
    ///
    /// # Errors
    /// Returns [`InvariantError::EmptyTree`] when the flat tree contains zero nodes.
    #[inline]
    pub fn root(&self) -> Result<&'a FlatNode<K, F>, InvariantError> {
        self.nodes.first().ok_or(InvariantError::EmptyTree)
    }

    /// Checked O(1) node lookup by preorder [`NodeIndex`].
    ///
    /// # Errors
    /// Returns [`InvariantError::NodeOutOfBounds`] when `index >= self.node_count()`.
    #[inline]
    pub fn get_node(&self, index: NodeIndex) -> Result<&'a FlatNode<K, F>, InvariantError> {
        let Ok(slot) = index.to_count() else {
            return Err(InvariantError::NodeOutOfBounds {
                index: u32::from(index),
                len: self.nodes.len(),
            });
        };
        self.nodes
            .get(usize::from(slot))
            .ok_or(InvariantError::NodeOutOfBounds {
                index: u32::from(index),
                len: self.nodes.len(),
            })
    }

    /// Validate every structural, UTF-8 boundary, containment, monotonicity, and sibling-link
    /// invariant against `source` in strictly iterative O(N) time and O(1) call stack.
    ///
    /// # Errors
    /// Returns the first [`InvariantError`] violated by this flat tree.
    pub fn validate(
        &self,
        source: ParserSource<'_>,
    ) -> Result<ValidatedFlatTree<'a, K, F>, InvariantError> {
        let Some(&root) = self.nodes.first() else {
            return Err(InvariantError::EmptyTree);
        };
        let Ok(total_index) = NodeIndex::try_from(self.nodes.len()) else {
            return Err(InvariantError::NodeCountOverflow {
                count: self.nodes.len(),
            });
        };
        let source_text = source.as_ref();
        let Ok(source_len) = SourceOffset::try_from(source_text.len()) else {
            return Err(InvariantError::SourceLengthOverflow {
                byte_len: source_text.len(),
            });
        };
        if root.subtree_end() != total_index {
            return Err(InvariantError::RootSubtreeMismatch {
                expected_end: u32::from(total_index),
                actual_end: u32::from(root.subtree_end()),
            });
        }
        if root.sibling_position() != SiblingPosition::Only {
            return Err(InvariantError::RootHasSiblings {
                position: root.sibling_position(),
            });
        }

        let mut frames: Vec<ValidationFrame> = Vec::with_capacity(DEFAULT_WALK_STACK_CAPACITY);
        let mut raw_idx = 0_usize;
        while raw_idx < self.nodes.len() || !frames.is_empty() {
            if let Some(&top) = frames.last()
                && usize::from(top.subtree_end_count) <= raw_idx
            {
                if frames.pop().is_none() {
                    break;
                }
                continue;
            }
            let Some(&node) = self.nodes.get(raw_idx) else {
                break;
            };
            let Ok(index) = NodeIndex::try_from(raw_idx) else {
                return Err(InvariantError::NodeCountOverflow {
                    count: self.nodes.len(),
                });
            };
            let span = node.span();
            source.validate_span(index, span, source_len)?;

            let subtree_end = node.subtree_end();
            let Ok(subtree_end_count) = subtree_end.to_count() else {
                return Err(InvariantError::InvalidSubtreeEnd {
                    index: u32::from(index),
                    subtree_end: u32::from(subtree_end),
                    node_count: self.nodes.len(),
                });
            };
            let subtree_end_usize = usize::from(subtree_end_count);
            let Some(min_end) = raw_idx.checked_add(1_usize) else {
                return Err(InvariantError::NodeCountOverflow {
                    count: self.nodes.len(),
                });
            };
            if subtree_end_usize < min_end || subtree_end_usize > self.nodes.len() {
                return Err(InvariantError::InvalidSubtreeEnd {
                    index: u32::from(index),
                    subtree_end: u32::from(subtree_end),
                    node_count: self.nodes.len(),
                });
            }
            if let Some(mut parent) = frames.pop() {
                let next_prev =
                    parent.check_child(index, subtree_end, span, node.sibling_position())?;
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
        Ok(ValidatedFlatTree { tree: *self })
    }

    /// Checked O(1) first direct child lookup for `index`.
    ///
    /// # Errors
    /// Returns [`InvariantError::NodeOutOfBounds`] when `index` is out of bounds.
    #[inline]
    pub fn first_child(&self, index: NodeIndex) -> Result<SiblingLink, InvariantError> {
        Ok(self.get_node(index)?.first_child(index))
    }

    /// Checked O(1) next direct sibling lookup for `index`.
    ///
    /// # Errors
    /// Returns [`InvariantError::NodeOutOfBounds`] when `index` is out of bounds.
    #[inline]
    pub fn next_sibling(&self, index: NodeIndex) -> Result<SiblingLink, InvariantError> {
        Ok(self.get_node(index)?.next_sibling())
    }

    /// Checked UTF-8 source slice for node `index` against `source`.
    ///
    /// # Errors
    /// Returns [`InvariantError`] when `index` is out of bounds or the node span is invalid for `source`.
    #[inline]
    pub fn slice_text<'src>(
        &self,
        index: NodeIndex,
        source: ParserSource<'src>,
    ) -> Result<ParserSource<'src>, InvariantError> {
        let node = self.get_node(index)?;
        let raw_idx = u32::from(index);
        let text: &'src str = source.into();
        let start = node.start();
        let end = node.end();
        if start > end {
            return Err(InvariantError::InvertedSpan {
                index: raw_idx,
                start: u32::from(start),
                end: u32::from(end),
            });
        }
        let Ok(start_offset) = start.to_byte_offset() else {
            return Err(InvariantError::NonUtf8Boundary {
                index: raw_idx,
                offset: u32::from(start),
            });
        };
        let Ok(end_offset) = end.to_byte_offset() else {
            return Err(InvariantError::NonUtf8Boundary {
                index: raw_idx,
                offset: u32::from(end),
            });
        };
        let start_pos = usize::from(start_offset);
        let end_pos = usize::from(end_offset);
        if end_pos > text.len() {
            let Ok(source_len) = u32::try_from(text.len()) else {
                return Err(InvariantError::SourceLengthOverflow {
                    byte_len: text.len(),
                });
            };
            return Err(InvariantError::SpanOutOfSourceBounds {
                index: raw_idx,
                end: u32::from(end),
                source_len,
            });
        }
        if !text.is_char_boundary(start_pos) {
            return Err(InvariantError::NonUtf8Boundary {
                index: raw_idx,
                offset: u32::from(start),
            });
        }
        if !text.is_char_boundary(end_pos) {
            return Err(InvariantError::NonUtf8Boundary {
                index: raw_idx,
                offset: u32::from(end),
            });
        }
        match text.get(start_pos..end_pos) {
            Some(slice) => Ok(ParserSource::from(slice)),
            None => Err(InvariantError::NonUtf8Boundary {
                index: raw_idx,
                offset: u32::from(end),
            }),
        }
    }
}

impl<'a, K, F> ValidatedFlatTree<'a, K, F>
where
    K: Copy,
    F: Copy,
{
    /// Underlying validated [`FlatTree`] view.
    #[must_use = "returns the validated FlatTree view"]
    #[inline]
    pub const fn as_flat_tree(&self) -> FlatTree<'a, K, F> {
        self.tree
    }

    /// Underlying contiguous slice of validated flat preorder nodes.
    #[must_use = "returns the validated flat node slice"]
    #[inline]
    pub const fn as_slice(&self) -> &'a [FlatNode<K, F>] {
        self.tree.as_slice()
    }

    /// Total number of nodes in this validated flat preorder tree.
    #[must_use = "returns the total node count in this validated flat tree"]
    #[inline]
    pub const fn node_count(&self) -> NodeCount {
        self.tree.node_count()
    }

    /// Checked reference to the validated root node at preorder index `0`.
    ///
    /// # Errors
    /// Returns [`InvariantError::EmptyTree`] if empty.
    #[inline]
    pub fn root(&self) -> Result<&'a FlatNode<K, F>, InvariantError> {
        self.tree.root()
    }

    /// Checked O(1) node lookup by preorder [`NodeIndex`].
    ///
    /// # Errors
    /// Returns [`InvariantError::NodeOutOfBounds`] when `index` is out of bounds.
    #[inline]
    pub fn get_node(&self, index: NodeIndex) -> Result<&'a FlatNode<K, F>, InvariantError> {
        self.tree.get_node(index)
    }

    /// Checked O(1) first direct child lookup for `index`.
    ///
    /// # Errors
    /// Returns [`InvariantError::NodeOutOfBounds`] when `index` is out of bounds.
    #[inline]
    pub fn first_child(&self, index: NodeIndex) -> Result<SiblingLink, InvariantError> {
        self.tree.first_child(index)
    }

    /// Checked O(1) next direct sibling lookup for `index`.
    ///
    /// # Errors
    /// Returns [`InvariantError::NodeOutOfBounds`] when `index` is out of bounds.
    #[inline]
    pub fn next_sibling(&self, index: NodeIndex) -> Result<SiblingLink, InvariantError> {
        self.tree.next_sibling(index)
    }

    /// Checked UTF-8 source slice for node `index` against `source`.
    ///
    /// # Errors
    /// Returns [`InvariantError`] when `index` is out of bounds or the node span is invalid for `source`.
    #[inline]
    pub fn slice_text<'src>(
        &self,
        index: NodeIndex,
        source: ParserSource<'src>,
    ) -> Result<ParserSource<'src>, InvariantError> {
        self.tree.slice_text(index, source)
    }
}

impl<K, F> FlatTreeBuilder<K, F>
where
    K: Copy,
    F: Copy,
{
    /// Total retained element capacity across both internal node and open-frame buffers.
    #[must_use = "returns the total retained flat-node and open-frame buffer capacity"]
    #[inline]
    pub fn retained_capacity(&self) -> BufferCapacity {
        BufferCapacity(self.nodes.capacity().saturating_add(self.frames.capacity()))
    }

    /// Current retained flat-node buffer capacity in elements.
    #[must_use = "returns the retained flat-node buffer capacity"]
    #[inline]
    pub fn retained_node_capacity(&self) -> BufferCapacity {
        BufferCapacity(self.nodes.capacity())
    }

    /// Current retained open-frame stack capacity in elements.
    #[must_use = "returns the retained open-frame buffer capacity"]
    #[inline]
    pub fn retained_frame_capacity(&self) -> BufferCapacity {
        BufferCapacity(self.frames.capacity())
    }

    /// Total number of nodes pushed into the builder so far.
    #[must_use = "returns the number of nodes pushed into the builder"]
    #[inline]
    pub fn node_count(&self) -> NodeCount {
        NodeCount(self.nodes.len())
    }

    /// Checked preorder [`NodeIndex`] that will be assigned to the next pushed node.
    ///
    /// # Errors
    /// Returns [`ParseError::NodeIndexOverflow`] if the current node count reached `NO_NODE`.
    #[inline]
    pub fn next_index(&self) -> Result<NodeIndex, ParseError> {
        NodeIndex::try_from(self.nodes.len())
    }

    /// Borrow all nodes pushed into the builder so far.
    #[must_use = "returns the slice of nodes emitted so far"]
    #[inline]
    pub fn nodes(&self) -> &[FlatNode<K, F>] {
        self.nodes.as_slice()
    }

    /// Borrow all nodes pushed so far as an unvalidated [`FlatTree`] view.
    #[must_use = "returns the flat tree view over emitted nodes"]
    #[inline]
    pub fn as_tree(&self) -> FlatTree<'_, K, F> {
        FlatTree {
            nodes: self.nodes.as_slice(),
        }
    }

    /// Checked O(1) read-only lookup of an already-pushed flat node by preorder `index`.
    ///
    /// # Errors
    /// Returns [`ParseError::InvalidTree`] with [`InvariantError::NodeOutOfBounds`] if `index` is out of bounds.
    #[inline]
    pub fn get_node(&self, index: NodeIndex) -> Result<&FlatNode<K, F>, ParseError> {
        let Ok(slot) = index.to_count() else {
            return Err(ParseError::InvalidTree(InvariantError::NodeOutOfBounds {
                index: u32::from(index),
                len: self.nodes.len(),
            }));
        };
        self.nodes
            .get(usize::from(slot))
            .ok_or(ParseError::InvalidTree(InvariantError::NodeOutOfBounds {
                index: u32::from(index),
                len: self.nodes.len(),
            }))
    }

    /// Checked O(1) lookup of the recorded [`SourceSpan`] of an already-pushed node.
    ///
    /// # Errors
    /// Returns [`ParseError::InvalidTree`] with [`InvariantError::NodeOutOfBounds`] if `index` is out of bounds.
    #[inline]
    pub fn node_span(&self, index: NodeIndex) -> Result<SourceSpan, ParseError> {
        Ok(self.get_node(index)?.span())
    }

    /// Finalize the built flat tree, verifying non-emptiness and balanced frame closure.
    ///
    /// # Errors
    /// Returns [`ParseError::UnclosedBuilderFrames`] when open frames remain, or
    /// [`ParseError::EmptyTree`] when zero nodes were pushed.
    #[inline]
    pub fn finish(&self) -> Result<FlatTree<'_, K, F>, ParseError> {
        if !self.frames.is_empty() {
            return Err(ParseError::UnclosedBuilderFrames {
                remaining: self.frames.len(),
            });
        }
        if self.nodes.is_empty() {
            return Err(ParseError::EmptyTree);
        }
        Ok(FlatTree {
            nodes: self.nodes.as_slice(),
        })
    }
}
