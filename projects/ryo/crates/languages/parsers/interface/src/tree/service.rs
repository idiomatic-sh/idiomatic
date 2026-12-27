//! Inherent operations for flat preorder indices, nodes, and trees.

use super::constants;
use super::errors::{ParseError, TreeInvariantError};
use super::schema::{NO_NODE, NodeIndex, SourceOffset};
use super::types::{
    FlatNode, FlatTree, LeafClass, NodeCount, OpenNodeHandle, ParserSource, SiblingLink,
    SiblingPosition, SiblingPresence, SourceSpan, ValidatedFlatTree,
};
use super::validation;

impl NodeIndex {
    /// Preorder index `0`, always occupied by the root node of a valid flat tree.
    pub const ROOT: Self = Self(0_u32);

    /// Advance to the immediately following preorder index, failing loudly at `NO_NODE - 1`.
    ///
    /// # Errors
    /// Returns [`ParseError::NodeIndexOverflow`] when incrementing reaches [`NO_NODE`].
    #[inline]
    pub fn checked_next(self) -> Result<Self, ParseError> {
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
}

impl SourceOffset {
    /// Byte offset `0` at the beginning of a source buffer.
    pub const ZERO: Self = Self(0_u32);
}

impl SourceSpan {
    /// Construct a half-open source span `[start, end)`.
    #[must_use = "returns the constructed half-open source span"]
    #[inline]
    pub const fn new(start: SourceOffset, end: SourceOffset) -> Self {
        Self { start, end }
    }

    /// Construct a zero-width source span positioned at `offset`.
    #[must_use = "returns the zero-width source span"]
    #[inline]
    pub const fn empty_at(offset: SourceOffset) -> Self {
        Self {
            start: offset,
            end: offset,
        }
    }
}

impl SiblingPosition {
    /// Whether this node has a preceding direct sibling.
    #[must_use = "returns whether a preceding direct sibling exists"]
    #[inline]
    pub const fn has_prev(self) -> SiblingPresence {
        match self {
            Self::Only | Self::First => SiblingPresence::Absent,
            Self::Middle | Self::Last => SiblingPresence::Present,
        }
    }

    /// Whether this node has a following direct sibling.
    #[must_use = "returns whether a following direct sibling exists"]
    #[inline]
    pub const fn has_next(self) -> SiblingPresence {
        match self {
            Self::Only | Self::Last => SiblingPresence::Absent,
            Self::First | Self::Middle => SiblingPresence::Present,
        }
    }

    /// Transition an existing child's position when a new following sibling is appended.
    #[must_use = "returns the updated sibling position"]
    #[inline]
    pub(super) const fn append_following_sibling(self) -> Self {
        match self {
            Self::Only | Self::First => Self::First,
            Self::Middle | Self::Last => Self::Middle,
        }
    }
}

impl<K, F> FlatNode<K, F>
where
    K: Copy,
    F: Copy,
{
    /// Construct a flat preorder node with explicit span, subtree bound, and sibling boundary position.
    #[must_use = "returns the constructed flat preorder node"]
    #[inline]
    pub const fn new(
        kind: K,
        field: F,
        span: SourceSpan,
        subtree_end: NodeIndex,
        sibling_position: SiblingPosition,
    ) -> Self {
        Self {
            start: span.start,
            end: span.end,
            subtree_end,
            kind,
            field,
            sibling_position,
        }
    }

    /// Language-specific AST production kind.
    #[must_use = "returns the node production kind"]
    #[inline]
    pub const fn kind(&self) -> K {
        self.kind
    }

    /// Incoming structural field from the parent production.
    #[must_use = "returns the incoming parent field role"]
    #[inline]
    pub const fn field(&self) -> F {
        self.field
    }

    /// Inclusive UTF-8 start byte offset.
    #[must_use = "returns the inclusive start byte offset"]
    #[inline]
    pub const fn start(&self) -> SourceOffset {
        self.start
    }

    /// Exclusive UTF-8 end byte offset.
    #[must_use = "returns the exclusive end byte offset"]
    #[inline]
    pub const fn end(&self) -> SourceOffset {
        self.end
    }

    /// Half-open UTF-8 source byte span.
    #[must_use = "returns the node byte span"]
    #[inline]
    pub const fn span(&self) -> SourceSpan {
        SourceSpan {
            start: self.start,
            end: self.end,
        }
    }

    /// Exclusive preorder index immediately following this node's entire subtree.
    #[must_use = "returns the exclusive subtree end node index"]
    #[inline]
    pub const fn subtree_end(&self) -> NodeIndex {
        self.subtree_end
    }

    /// Precomputed sibling boundary position within the parent container.
    #[must_use = "returns the precomputed sibling boundary position"]
    #[inline]
    pub const fn sibling_position(&self) -> SiblingPosition {
        self.sibling_position
    }

    /// Classify whether this node at `self_index` is a leaf or branch in O(1).
    #[must_use = "returns whether the node is a branch or leaf"]
    #[inline]
    pub const fn leaf_class(&self, self_index: NodeIndex) -> LeafClass {
        let Some(next) = self_index.0.checked_add(1_u32) else {
            return LeafClass::Leaf;
        };
        if self.subtree_end.0 > next {
            LeafClass::Branch
        } else {
            LeafClass::Leaf
        }
    }

    /// Resolve the first direct child of this node at `self_index` in O(1).
    #[must_use = "returns the first direct child link"]
    #[inline]
    pub const fn first_child(&self, self_index: NodeIndex) -> SiblingLink {
        let Some(next) = self_index.0.checked_add(1_u32) else {
            return SiblingLink::None;
        };
        if next < self.subtree_end.0 {
            SiblingLink::Node(NodeIndex(next))
        } else {
            SiblingLink::None
        }
    }

    /// Resolve the next direct sibling of this node in O(1).
    #[must_use = "returns the next direct sibling link"]
    #[inline]
    pub const fn next_sibling(&self) -> SiblingLink {
        match self.sibling_position.has_next() {
            SiblingPresence::Absent => SiblingLink::None,
            SiblingPresence::Present => SiblingLink::Node(self.subtree_end),
        }
    }
}

impl<'a, K, F> FlatTree<'a, K, F> {
    /// Borrow a contiguous flat preorder node slice as an unvalidated [`FlatTree`] view.
    ///
    /// Call [`Self::validate`] or [`validation::validate_flat_tree`] before relying on structural
    /// invariants.
    #[must_use = "returns the borrowed flat tree view"]
    #[inline]
    pub const fn from_slice(nodes: &'a [FlatNode<K, F>]) -> Self {
        Self { nodes }
    }

    /// Expose the underlying contiguous flat preorder node slice.
    #[must_use = "returns the contiguous flat node slice"]
    #[inline]
    pub const fn as_slice(&self) -> &'a [FlatNode<K, F>] {
        self.nodes
    }

    /// Total number of nodes stored in this flat tree.
    #[must_use = "returns the total flat node count"]
    #[inline]
    pub const fn node_count(&self) -> NodeCount {
        NodeCount(self.nodes.len())
    }

    /// Look up the root node at index `0`, failing loudly when the tree is empty.
    ///
    /// # Errors
    /// Returns [`TreeInvariantError::EmptyTree`] when the node slice is empty.
    #[inline]
    pub fn root(&self) -> Result<&'a FlatNode<K, F>, TreeInvariantError> {
        match self.nodes.first() {
            Some(node) => Ok(node),
            None => Err(TreeInvariantError::EmptyTree),
        }
    }

    /// Checked O(1) lookup of the node at `index`, never fabricating silent zero-span placeholders.
    ///
    /// # Errors
    /// Returns [`TreeInvariantError::NodeOutOfBounds`] when `index` is out of bounds.
    #[inline]
    pub fn get_node(&self, index: NodeIndex) -> Result<&'a FlatNode<K, F>, TreeInvariantError> {
        let Ok(pos) = constants::node_index_to_usize(index) else {
            return Err(TreeInvariantError::NodeOutOfBounds {
                index: u32::from(index),
                len: self.nodes.len(),
            });
        };
        match self.nodes.get(pos) {
            Some(node) => Ok(node),
            None => Err(TreeInvariantError::NodeOutOfBounds {
                index: u32::from(index),
                len: self.nodes.len(),
            }),
        }
    }
}

impl<'a, K, F> FlatTree<'a, K, F>
where
    K: Copy,
    F: Copy,
{
    /// Validate every structural and UTF-8 span invariant against `source` and promote this view
    /// into a [`ValidatedFlatTree`].
    ///
    /// # Errors
    /// Returns the first [`TreeInvariantError`] discovered by [`validation::validate_flat_tree`].
    #[inline]
    pub fn validate(
        self,
        source: ParserSource<'_>,
    ) -> Result<ValidatedFlatTree<'a, K, F>, TreeInvariantError> {
        validation::validate_flat_tree(self, source)?;
        Ok(ValidatedFlatTree { tree: self })
    }

    /// Resolve the first direct child of `index` in O(1).
    ///
    /// # Errors
    /// Returns [`TreeInvariantError::NodeOutOfBounds`] when `index` is out of bounds.
    #[inline]
    pub fn first_child(&self, index: NodeIndex) -> Result<SiblingLink, TreeInvariantError> {
        let node = self.get_node(index)?;
        Ok(node.first_child(index))
    }

    /// Resolve the next direct sibling of `index` in O(1).
    ///
    /// # Errors
    /// Returns [`TreeInvariantError::NodeOutOfBounds`] when `index` is out of bounds.
    #[inline]
    pub fn next_sibling(&self, index: NodeIndex) -> Result<SiblingLink, TreeInvariantError> {
        let node = self.get_node(index)?;
        Ok(node.next_sibling())
    }

    /// Borrow the checked UTF-8 source slice covered by `index`.
    ///
    /// # Errors
    /// Returns [`TreeInvariantError`] if `index` is out of bounds or its span is invalid for `source`.
    #[inline]
    pub fn slice_text<'src>(
        &self,
        index: NodeIndex,
        source: ParserSource<'src>,
    ) -> Result<ParserSource<'src>, TreeInvariantError> {
        let node = self.get_node(index)?;
        let raw = source.0;
        let idx_raw = u32::from(index);
        let Ok(source_len) = SourceOffset::try_from(raw.len()) else {
            return Err(TreeInvariantError::SourceLengthOverflow {
                byte_len: raw.len(),
            });
        };
        if node.start > node.end {
            return Err(TreeInvariantError::InvertedSpan {
                index: idx_raw,
                start: u32::from(node.start),
                end: u32::from(node.end),
            });
        }
        if node.end > source_len {
            return Err(TreeInvariantError::SpanOutOfSourceBounds {
                index: idx_raw,
                end: u32::from(node.end),
                source_len: u32::from(source_len),
            });
        }
        let Ok(start_pos) = constants::offset_to_usize(node.start) else {
            return Err(TreeInvariantError::NonUtf8Boundary {
                index: idx_raw,
                offset: u32::from(node.start),
            });
        };
        let Ok(end_pos) = constants::offset_to_usize(node.end) else {
            return Err(TreeInvariantError::NonUtf8Boundary {
                index: idx_raw,
                offset: u32::from(node.end),
            });
        };
        if !raw.is_char_boundary(start_pos) {
            return Err(TreeInvariantError::NonUtf8Boundary {
                index: idx_raw,
                offset: u32::from(node.start),
            });
        }
        if !raw.is_char_boundary(end_pos) {
            return Err(TreeInvariantError::NonUtf8Boundary {
                index: idx_raw,
                offset: u32::from(node.end),
            });
        }
        match raw.get(start_pos..end_pos) {
            Some(slice) => Ok(ParserSource(slice)),
            None => Err(TreeInvariantError::SpanOutOfSourceBounds {
                index: idx_raw,
                end: u32::from(node.end),
                source_len: u32::from(source_len),
            }),
        }
    }
}

impl<'a, K, F> ValidatedFlatTree<'a, K, F> {
    /// Consume this proof wrapper and return the underlying [`FlatTree`] view.
    #[must_use = "returns the underlying flat tree view"]
    #[inline]
    pub const fn into_flat_tree(self) -> FlatTree<'a, K, F> {
        self.tree
    }

    /// Expose the validated contiguous flat preorder node slice.
    #[must_use = "returns the validated flat node slice"]
    #[inline]
    pub const fn as_slice(&self) -> &'a [FlatNode<K, F>] {
        self.tree.as_slice()
    }

    /// Total number of nodes stored in this validated flat tree.
    #[must_use = "returns the total flat node count"]
    #[inline]
    pub const fn node_count(&self) -> NodeCount {
        self.tree.node_count()
    }

    /// Look up the root node at index `0`.
    ///
    /// # Errors
    /// Returns [`TreeInvariantError::EmptyTree`] if the slice is empty.
    #[inline]
    pub fn root(&self) -> Result<&'a FlatNode<K, F>, TreeInvariantError> {
        self.tree.root()
    }

    /// Checked O(1) lookup of the node at `index`.
    ///
    /// # Errors
    /// Returns [`TreeInvariantError::NodeOutOfBounds`] when `index` is out of bounds.
    #[inline]
    pub fn get_node(&self, index: NodeIndex) -> Result<&'a FlatNode<K, F>, TreeInvariantError> {
        self.tree.get_node(index)
    }
}

impl<K, F> ValidatedFlatTree<'_, K, F>
where
    K: Copy,
    F: Copy,
{
    /// Resolve the first direct child of `index` in O(1).
    ///
    /// # Errors
    /// Returns [`TreeInvariantError::NodeOutOfBounds`] when `index` is out of bounds.
    #[inline]
    pub fn first_child(&self, index: NodeIndex) -> Result<SiblingLink, TreeInvariantError> {
        self.tree.first_child(index)
    }

    /// Resolve the next direct sibling of `index` in O(1).
    ///
    /// # Errors
    /// Returns [`TreeInvariantError::NodeOutOfBounds`] when `index` is out of bounds.
    #[inline]
    pub fn next_sibling(&self, index: NodeIndex) -> Result<SiblingLink, TreeInvariantError> {
        self.tree.next_sibling(index)
    }

    /// Borrow the checked UTF-8 source slice covered by `index`.
    ///
    /// # Errors
    /// Returns [`TreeInvariantError`] if `index` is out of bounds or its span is invalid for `source`.
    #[inline]
    pub fn slice_text<'src>(
        &self,
        index: NodeIndex,
        source: ParserSource<'src>,
    ) -> Result<ParserSource<'src>, TreeInvariantError> {
        self.tree.slice_text(index, source)
    }
}

impl OpenNodeHandle {
    /// Preorder index assigned to the opened node.
    #[must_use = "returns the opened node preorder index"]
    #[inline]
    pub const fn index(self) -> NodeIndex {
        self.index
    }
}
