//! Pure data definitions and transparent conversions for compact flat preorder trees.

use super::errors::SiblingPosition;
use super::schema::{NodeIndex, SourceOffset};

/// Half-open UTF-8 byte span `[start, end)` inside a parsed source buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SourceSpan {
    /// Inclusive UTF-8 start byte offset.
    pub start: SourceOffset,
    /// Exclusive UTF-8 end byte offset.
    pub end: SourceOffset,
}

/// Whether a direct sibling exists on one side of a node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum SiblingPresence {
    /// No direct sibling exists on this side.
    Absent,
    /// At least one direct sibling exists on this side.
    Present,
}

/// Explicit checked link to a direct child or next sibling node without bare `Option`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SiblingLink {
    /// No target node exists.
    None,
    /// Link points to a valid flat preorder node index.
    Node(NodeIndex),
}

/// Whether a flat node owns direct child productions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum LeafClass {
    /// Node contains at least one direct child production (`subtree_end > index + 1`).
    Branch,
    /// Node has zero direct child productions (`subtree_end == index + 1`).
    Leaf,
}

/// Borrowed UTF-8 source text passed to parsers and structural validators.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParserSource<'a>(pub(super) &'a str);

impl<'a> From<&'a str> for ParserSource<'a> {
    #[inline]
    fn from(text: &'a str) -> Self {
        Self(text)
    }
}

impl<'a> From<ParserSource<'a>> for &'a str {
    #[inline]
    fn from(source: ParserSource<'a>) -> Self {
        source.0
    }
}

impl AsRef<str> for ParserSource<'_> {
    #[inline]
    fn as_ref(&self) -> &str {
        self.0
    }
}

/// Typed widened UTF-8 byte offset inside a host-sized source slice.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ByteOffset(pub(super) usize);

impl From<usize> for ByteOffset {
    #[inline]
    fn from(offset: usize) -> Self {
        Self(offset)
    }
}

impl From<ByteOffset> for usize {
    #[inline]
    fn from(offset: ByteOffset) -> Self {
        offset.0
    }
}

/// Typed count or widened preorder slot of flat AST nodes.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeCount(pub(super) usize);

impl From<usize> for NodeCount {
    #[inline]
    fn from(count: usize) -> Self {
        Self(count)
    }
}

impl From<NodeCount> for usize {
    #[inline]
    fn from(count: NodeCount) -> Self {
        count.0
    }
}

/// Typed buffer capacity limit or retained capacity measurement in elements.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BufferCapacity(pub(super) usize);

impl From<usize> for BufferCapacity {
    #[inline]
    fn from(capacity: usize) -> Self {
        Self(capacity)
    }
}

impl From<BufferCapacity> for usize {
    #[inline]
    fn from(capacity: BufferCapacity) -> Self {
        capacity.0
    }
}

/// Pre-reservation capacities for constructing a [`FlatTreeBuilder`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuilderCapacity {
    /// Initial capacity reserved for emitted flat nodes.
    pub nodes: BufferCapacity,
    /// Initial capacity reserved for open branch frames.
    pub frames: BufferCapacity,
}

/// Input fields used to construct a [`FlatNode`] via `FlatNode::from`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlatNodeParts<K, F> {
    /// Language-specific AST production kind.
    pub kind: K,
    /// Incoming structural field from the enclosing parent production.
    pub field: F,
    /// Half-open UTF-8 source byte span `[start, end)`.
    pub span: SourceSpan,
    /// Exclusive preorder index marking the end of this node's subtree.
    pub subtree_end: NodeIndex,
    /// Precomputed direct-sibling boundary classification.
    pub sibling_position: SiblingPosition,
}

/// Compact 16-byte-friendly flat preorder AST node (`size_of == 16` for 1-to-2-byte `K` and 1-byte `F`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlatNode<K, F> {
    /// Inclusive UTF-8 start byte offset in source text.
    pub(super) start: SourceOffset,
    /// Exclusive UTF-8 end byte offset in source text.
    pub(super) end: SourceOffset,
    /// Exclusive preorder index marking the end of this node's subtree.
    pub(super) subtree_end: NodeIndex,
    /// Language-specific AST production kind.
    pub(super) kind: K,
    /// Incoming structural field from the enclosing parent production.
    pub(super) field: F,
    /// Precomputed direct-sibling boundary classification enabling O(1) `next_sibling`.
    pub(super) sibling_position: SiblingPosition,
}

/// Borrowed read-only view over a contiguous flat preorder node array.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlatTree<'a, K, F> {
    /// Contiguous flat preorder node slice.
    pub(super) nodes: &'a [FlatNode<K, F>],
}

/// Borrowed flat preorder tree proven to satisfy every structural and UTF-8 span invariant
/// against its source text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ValidatedFlatTree<'a, K, F> {
    /// Validated flat preorder node view.
    pub(super) tree: FlatTree<'a, K, F>,
}

/// Output returned by [`crate::parser::interface::ParserSessionServicePort::parse`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParsedTree<'a, K, F, E> {
    /// Borrowed validated flat preorder AST.
    pub tree: FlatTree<'a, K, F>,
    /// Language-specific side-table or auxiliary parse metadata.
    pub extra: E,
}

/// Opaque LIFO handle returned by opening a branch node and consumed when closing it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenNodeHandle {
    /// Preorder index of the opened branch node.
    pub(super) index: NodeIndex,
}

/// Active open parent frame tracked inside [`FlatTreeBuilder`].
#[derive(Clone, Copy, Debug)]
pub(super) struct BuilderOpenFrame {
    /// Preorder index of the open parent node.
    pub(super) index: NodeIndex,
    /// Preorder index of the most recently pushed direct child of this parent.
    pub(super) last_child: SiblingLink,
}

/// Reusable O(1)-stack flat preorder tree buffer with O(1) incremental sibling linking and bounded capacity reset.
#[derive(Debug)]
pub struct FlatTreeBuilder<K, F> {
    /// Contiguous flat preorder node buffer.
    pub(super) nodes: Vec<FlatNode<K, F>>,
    /// Explicit stack of open branch frames awaiting `close_node`.
    pub(super) frames: Vec<BuilderOpenFrame>,
    /// Most recent top-level node pushed outside any open frame.
    pub(super) last_root: SiblingLink,
}
