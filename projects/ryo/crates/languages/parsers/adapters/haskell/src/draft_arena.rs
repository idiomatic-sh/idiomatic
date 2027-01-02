//! Passive reusable linked draft AST arena for pure-Rust iterative Haskell parsing.

use crate::fields::Field;
use crate::syntax::NodeKind;
use ryo_parser::tree::errors::{InvariantError, ParseError};
use ryo_parser::tree::schema::{DEFAULT_WALK_STACK_CAPACITY, NodeIndex, SourceOffset};
use ryo_parser::tree::types::{BufferCapacity, LeafClass, NodeCount, SiblingLink, SourceSpan};

/// Whether a [`HsDraftNode`] is already linked as a child of a parent node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HsAttachState {
    /// Detached draft node available to attach to a parent.
    Detached,
    /// Already linked under a parent node.
    Attached,
}

/// Passive linked draft AST node owned by [`HsDraftArena`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct HsDraftNode {
    /// Haskell AST production kind.
    kind: NodeKind,
    /// Incoming structural parent field.
    field: Field,
    /// Inclusive UTF-8 start byte offset.
    start: SourceOffset,
    /// Exclusive UTF-8 end byte offset.
    end: SourceOffset,
    /// First direct child link (`SiblingLink::None` for leaves).
    first_child: SiblingLink,
    /// Last direct child link (`SiblingLink::None` for leaves).
    last_child: SiblingLink,
    /// Next direct sibling link (`SiblingLink::None` for last child).
    next_sibling: SiblingLink,
    /// Whether this node is already attached under a parent.
    attached: HsAttachState,
}

impl HsDraftNode {
    /// Haskell AST production kind.
    #[inline]
    pub(crate) const fn kind(self) -> NodeKind {
        self.kind
    }

    /// Incoming structural parent field.
    #[inline]
    pub(crate) const fn field(self) -> Field {
        self.field
    }

    /// Inclusive start byte offset.
    #[inline]
    pub(crate) const fn start(self) -> SourceOffset {
        self.start
    }

    /// Exclusive end byte offset.
    #[inline]
    pub(crate) const fn end(self) -> SourceOffset {
        self.end
    }

    /// First direct child link.
    #[inline]
    pub(crate) const fn first_child(self) -> SiblingLink {
        self.first_child
    }

    /// Next direct sibling link.
    #[inline]
    pub(crate) const fn next_sibling(self) -> SiblingLink {
        self.next_sibling
    }

    /// Classify whether this draft node currently has children.
    #[inline]
    pub(crate) const fn leaf_class(self) -> LeafClass {
        match self.first_child {
            SiblingLink::None => LeafClass::Leaf,
            SiblingLink::Node(_) => LeafClass::Branch,
        }
    }

    /// Update production kind in place.
    #[inline]
    pub(crate) const fn set_kind(&mut self, kind: NodeKind) {
        self.kind = kind;
    }

    /// Update exclusive end byte offset in place.
    #[inline]
    pub(crate) const fn set_end(&mut self, end: SourceOffset) {
        self.end = end;
    }
}

/// Iterative bottom-up span-propagation stack frame over [`HsDraftArena`].
#[derive(Clone, Copy, Debug)]
struct HsSpanFrame {
    /// Draft node index whose span is being accumulated.
    idx: NodeIndex,
    /// Next unvisited direct child link (`SiblingLink::None` when complete).
    next_child: SiblingLink,
    /// Minimum inclusive start offset seen across this node and its descendants.
    min_start: SourceOffset,
    /// Maximum exclusive end offset seen across this node and its descendants.
    max_end: SourceOffset,
}

/// Passive reusable linked draft AST arena owned by [`crate::arena::HsScratch`].
#[derive(Debug)]
pub(crate) struct HsDraftArena {
    /// Linked draft nodes allocated during parsing.
    nodes: Vec<HsDraftNode>,
    /// Reusable explicit bottom-up span-propagation stack.
    span_stack: Vec<HsSpanFrame>,
}

impl HsDraftArena {
    /// Allocate an empty draft arena with zero heap capacity.
    #[inline]
    pub(crate) const fn empty() -> Self {
        Self {
            nodes: Vec::new(),
            span_stack: Vec::new(),
        }
    }

    /// Total retained element capacity across draft nodes and span-propagation stack.
    #[inline]
    pub(crate) fn retained_capacity(&self) -> BufferCapacity {
        BufferCapacity::from(
            self.nodes
                .capacity()
                .saturating_add(self.span_stack.capacity()),
        )
    }

    /// Total number of allocated draft nodes.
    #[inline]
    pub(crate) fn node_count(&self) -> NodeCount {
        NodeCount::from(self.nodes.len())
    }

    /// Ensure capacity for at least `min_capacity` draft nodes.
    #[inline]
    pub(crate) fn reserve(&mut self, min_capacity: BufferCapacity) {
        let target = usize::from(min_capacity);
        if self.nodes.capacity() < target {
            self.nodes.reserve(target.saturating_sub(self.nodes.len()));
        }
    }

    /// Clear all draft nodes and span stack and shrink capacities back to bounded caps.
    #[inline]
    pub(crate) fn release_scratch(
        &mut self,
        max_node_cap: BufferCapacity,
        max_stack_cap: BufferCapacity,
    ) {
        let node_cap = usize::from(max_node_cap);
        self.nodes.clear();
        if self.nodes.capacity() > node_cap {
            self.nodes.shrink_to(node_cap);
        }
        let stack_cap = usize::from(max_stack_cap);
        self.span_stack.clear();
        if self.span_stack.capacity() > stack_cap {
            self.span_stack.shrink_to(stack_cap);
        }
    }

    /// Checked read lookup of draft node `index`.
    #[inline]
    pub(crate) fn get(&self, index: NodeIndex) -> Result<&HsDraftNode, ParseError> {
        let pos = usize::try_from(u32::from(index)).map_err(|_| ParseError::NodeIndexOverflow { index: usize::MAX })?;
        self.nodes
            .get(pos)
            .ok_or(ParseError::InvalidTree(InvariantError::NodeOutOfBounds {
                index: u32::from(index),
                len: self.nodes.len(),
            }))
    }

    /// Checked mutable lookup of draft node `index`.
    #[inline]
    pub(crate) fn get_mut(&mut self, index: NodeIndex) -> Result<&mut HsDraftNode, ParseError> {
        let pos = usize::try_from(u32::from(index)).map_err(|_| ParseError::NodeIndexOverflow { index: usize::MAX })?;
        let len = self.nodes.len();
        self.nodes
            .get_mut(pos)
            .ok_or(ParseError::InvalidTree(InvariantError::NodeOutOfBounds {
                index: u32::from(index),
                len,
            }))
    }

    /// Checked span lookup of draft node `index`.
    #[inline]
    pub(crate) fn span(&self, index: NodeIndex) -> Result<SourceSpan, ParseError> {
        let node = self.get(index)?;
        Ok(SourceSpan { start: node.start, end: node.end })
    }

    /// Allocate one detached [`HsDraftNode`] and return its checked [`NodeIndex`].
    #[inline]
    pub(crate) fn alloc(
        &mut self,
        kind: NodeKind,
        field: Field,
        span: SourceSpan,
    ) -> Result<NodeIndex, ParseError> {
        let idx = NodeIndex::try_from(self.nodes.len())?;
        self.nodes.push(HsDraftNode {
            kind,
            field,
            start: span.start,
            end: span.end,
            first_child: SiblingLink::None,
            last_child: SiblingLink::None,
            next_sibling: SiblingLink::None,
            attached: HsAttachState::Detached,
        });
        Ok(idx)
    }

    /// Append `child` to the tail of `parent`'s direct children in O(1) and widen `parent`'s span.
    #[inline]
    pub(crate) fn append_child_with_field(
        &mut self,
        parent: NodeIndex,
        child: NodeIndex,
        field: Field,
    ) -> Result<(), ParseError> {
        let len = self.nodes.len();
        if parent == child {
            return Err(ParseError::InvalidTree(InvariantError::InvalidSubtreeEnd {
                index: u32::from(parent),
                subtree_end: u32::from(child),
                node_count: len,
            }));
        }
        let parent_pos = usize::try_from(u32::from(parent)).map_err(|_| ParseError::NodeIndexOverflow { index: usize::MAX })?;
        if parent_pos >= len {
            return Err(ParseError::InvalidTree(InvariantError::NodeOutOfBounds {
                index: u32::from(parent),
                len,
            }));
        }
        let child_pos = usize::try_from(u32::from(child)).map_err(|_| ParseError::NodeIndexOverflow { index: usize::MAX })?;
        let Some(child_slot) = self.nodes.get_mut(child_pos) else {
            return Err(ParseError::InvalidTree(InvariantError::NodeOutOfBounds {
                index: u32::from(child),
                len,
            }));
        };
        if child_slot.attached == HsAttachState::Attached {
            return Err(ParseError::InvalidTree(InvariantError::InvalidSubtreeEnd {
                index: u32::from(parent),
                subtree_end: u32::from(child),
                node_count: len,
            }));
        }
        child_slot.field = field;
        child_slot.next_sibling = SiblingLink::None;
        child_slot.attached = HsAttachState::Attached;
        let (child_start, child_end) = (child_slot.start, child_slot.end);

        let Some(parent_slot) = self.nodes.get_mut(parent_pos) else {
            return Err(ParseError::InvalidTree(InvariantError::NodeOutOfBounds {
                index: u32::from(parent),
                len,
            }));
        };
        if child_start < parent_slot.start {
            parent_slot.start = child_start;
        }
        if child_end > parent_slot.end {
            parent_slot.end = child_end;
        }
        let prev_last = parent_slot.last_child;
        if parent_slot.first_child == SiblingLink::None {
            parent_slot.first_child = SiblingLink::Node(child);
        }
        parent_slot.last_child = SiblingLink::Node(child);
        if let SiblingLink::Node(prev_idx) = prev_last {
            let prev_pos = usize::try_from(u32::from(prev_idx)).map_err(|_| ParseError::NodeIndexOverflow { index: usize::MAX })?;
            if let Some(prev_slot) = self.nodes.get_mut(prev_pos) {
                prev_slot.next_sibling = SiblingLink::Node(child);
            }
        }
        Ok(())
    }

    /// Widen `index`'s span so it covers `span` (never shrinking either edge).
    #[inline]
    pub(crate) fn expand_span(
        &mut self,
        index: NodeIndex,
        span: SourceSpan,
    ) -> Result<(), ParseError> {
        let node = self.get_mut(index)?;
        if span.start < node.start {
            node.start = span.start;
        }
        if span.end > node.end {
            node.end = span.end;
        }
        Ok(())
    }

    /// Extend `index`'s exclusive end offset to at least `end` (never shrinking).
    #[inline]
    pub(crate) fn expand_end(
        &mut self,
        index: NodeIndex,
        end: SourceOffset,
    ) -> Result<(), ParseError> {
        let node = self.get_mut(index)?;
        if end > node.end {
            node.end = end;
        }
        Ok(())
    }

    /// Iteratively propagate descendant byte spans bottom-up across every branch under `root`.
    pub(crate) fn propagate_spans(&mut self, root: NodeIndex) -> Result<(), ParseError> {
        let Ok(root_pos) = usize::try_from(u32::from(root)) else {
            return Err(ParseError::EmptyTree);
        };
        let Some(&root_node) = self.nodes.get(root_pos) else {
            return Err(ParseError::EmptyTree);
        };
        if root_node.first_child == SiblingLink::None {
            return Ok(());
        }
        self.span_stack.clear();
        if self.span_stack.capacity() > DEFAULT_WALK_STACK_CAPACITY {
            self.span_stack.shrink_to(DEFAULT_WALK_STACK_CAPACITY);
        }
        if self.span_stack.capacity() < DEFAULT_WALK_STACK_CAPACITY {
            self.span_stack
                .reserve(DEFAULT_WALK_STACK_CAPACITY.saturating_sub(self.span_stack.len()));
        }
        self.span_stack.push(HsSpanFrame {
            idx: root,
            next_child: root_node.first_child,
            min_start: root_node.start,
            max_end: root_node.end,
        });
        while let Some(top) = self.span_stack.last_mut() {
            let SiblingLink::Node(child_idx) = top.next_child else {
                let done_idx = top.idx;
                let done_start = top.min_start;
                let done_end = top.max_end;
                match self.span_stack.pop() {
                    Some(_) | None => {}
                }
                if done_idx != root {
                    let done_pos = usize::try_from(u32::from(done_idx)).map_err(|_| ParseError::NodeIndexOverflow { index: usize::MAX })?;
                    if let Some(slot) = self.nodes.get_mut(done_pos) {
                        slot.start = done_start;
                        slot.end = done_end;
                    }
                }
                if let Some(parent) = self.span_stack.last_mut() {
                    if done_start < parent.min_start {
                        parent.min_start = done_start;
                    }
                    if done_end > parent.max_end {
                        parent.max_end = done_end;
                    }
                }
                continue;
            };
            let child_pos = usize::try_from(u32::from(child_idx)).map_err(|_| ParseError::NodeIndexOverflow { index: usize::MAX })?;
            let Some(&child_node) = self.nodes.get(child_pos) else {
                return Err(ParseError::InvalidTree(InvariantError::NodeOutOfBounds {
                    index: u32::from(child_idx),
                    len: self.nodes.len(),
                }));
            };
            top.next_child = child_node.next_sibling;
            if child_node.first_child == SiblingLink::None {
                if child_node.start < top.min_start {
                    top.min_start = child_node.start;
                }
                if child_node.end > top.max_end {
                    top.max_end = child_node.end;
                }
            } else {
                self.span_stack.push(HsSpanFrame {
                    idx: child_idx,
                    next_child: child_node.first_child,
                    min_start: child_node.start,
                    max_end: child_node.end,
                });
            }
        }
        Ok(())
    }
}
