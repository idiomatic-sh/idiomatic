//! Passive reusable linked draft AST arena for pure-Rust iterative Elixir parsing.

use crate::operators::Operator;
use crate::schema::DraftCallFlags;
use crate::syntax::{Field, NodeKind};
use ryo_parser::tree::errors::{InvariantError, ParseError};
use ryo_parser::tree::schema::{NodeIndex, SourceOffset};
use ryo_parser::tree::types::{BufferCapacity, LeafClass, NodeCount, SiblingLink, SourceSpan};

/// Language-specific draft metadata carried inside [`ElixirDraftNode`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ElixirDraftMeta {
    /// Operator tag carried by operator/dot/stab nodes.
    pub(crate) op: Operator,
    /// Packed call-attachment flags (`DRAFT_FLAG_HAS_ARGS`, `DRAFT_FLAG_HAS_DO`, `DRAFT_FLAG_IS_RANGE`).
    pub(crate) call_flags: DraftCallFlags,
}

/// Whether an [`ElixirDraftNode`] is already linked as a child of a parent node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ElixirAttachState {
    /// Detached draft node available to attach to a parent.
    Detached,
    /// Already linked under a parent node.
    Attached,
}

/// Passive linked draft AST node owned by [`ElixirDraftArena`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct ElixirDraftNode {
    /// Elixir AST production kind.
    kind: NodeKind,
    /// Incoming structural parent field.
    field: Field,
    /// Inclusive UTF-8 start byte offset.
    start: SourceOffset,
    /// Exclusive UTF-8 end byte offset.
    end: SourceOffset,
    /// Operator and call-attachment metadata.
    meta: ElixirDraftMeta,
    /// First direct child link (`SiblingLink::None` for leaves).
    first_child: SiblingLink,
    /// Last direct child link (`SiblingLink::None` for leaves).
    last_child: SiblingLink,
    /// Next direct sibling link (`SiblingLink::None` for last child).
    next_sibling: SiblingLink,
    /// Whether this node is already attached under a parent.
    attached: ElixirAttachState,
}

impl ElixirDraftNode {
    /// Elixir AST production kind.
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

    /// Read operator and call-attachment metadata.
    #[inline]
    pub(crate) const fn meta(self) -> ElixirDraftMeta {
        self.meta
    }

    /// Mutable access to operator and call-attachment metadata.
    #[inline]
    pub(crate) const fn meta_mut(&mut self) -> &mut ElixirDraftMeta {
        &mut self.meta
    }

    /// First direct child link.
    #[inline]
    pub(crate) const fn first_child(self) -> SiblingLink {
        self.first_child
    }

    /// Last direct child link.
    #[inline]
    pub(crate) const fn last_child(self) -> SiblingLink {
        self.last_child
    }

    /// Next direct sibling link.
    #[inline]
    pub(crate) const fn next_sibling(self) -> SiblingLink {
        self.next_sibling
    }

    /// Classify whether this draft node currently has children (`Branch`) or not (`Leaf`).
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

    /// Update incoming field in place.
    #[inline]
    pub(crate) const fn set_field(&mut self, field: Field) {
        self.field = field;
    }

    /// Update inclusive start byte offset in place.
    #[inline]
    pub(crate) const fn set_start(&mut self, start: SourceOffset) {
        self.start = start;
    }

    /// Update exclusive end byte offset in place.
    #[inline]
    pub(crate) const fn set_end(&mut self, end: SourceOffset) {
        self.end = end;
    }
}

/// Passive reusable linked draft AST arena owned by [`crate::Storage`].
#[derive(Debug)]
pub(crate) struct ElixirDraftArena {
    /// Linked draft nodes allocated during parsing.
    nodes: Vec<ElixirDraftNode>,
}

impl ElixirDraftArena {
    /// Allocate an empty draft arena with zero heap capacity.
    #[inline]
    pub(crate) const fn empty() -> Self {
        Self { nodes: Vec::new() }
    }

    /// Current retained node vector capacity in elements.
    #[cfg(test)]
    #[inline]
    pub(crate) fn retained_node_capacity(&self) -> BufferCapacity {
        BufferCapacity::from(self.nodes.capacity())
    }

    /// Total retained element capacity.
    #[inline]
    pub(crate) fn retained_capacity(&self) -> BufferCapacity {
        BufferCapacity::from(self.nodes.capacity())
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

    /// Clear all draft nodes and shrink retained capacity back to `max_node_cap`.
    #[inline]
    pub(crate) fn release_scratch(&mut self, max_node_cap: BufferCapacity) {
        let cap = usize::from(max_node_cap);
        self.nodes.clear();
        if self.nodes.capacity() > cap {
            self.nodes.shrink_to(cap);
        }
    }

    /// Checked read lookup of draft node `index`.
    #[inline]
    pub(crate) fn get(&self, index: NodeIndex) -> Result<&ElixirDraftNode, ParseError> {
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
    pub(crate) fn get_mut(&mut self, index: NodeIndex) -> Result<&mut ElixirDraftNode, ParseError> {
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

    /// Allocate one detached [`ElixirDraftNode`] and return its checked [`NodeIndex`].
    #[inline]
    pub(crate) fn alloc(
        &mut self,
        kind: NodeKind,
        field: Field,
        span: SourceSpan,
        meta: ElixirDraftMeta,
    ) -> Result<NodeIndex, ParseError> {
        let idx = NodeIndex::try_from(self.nodes.len())?;
        self.nodes.push(ElixirDraftNode {
            kind,
            field,
            start: span.start,
            end: span.end,
            meta,
            first_child: SiblingLink::None,
            last_child: SiblingLink::None,
            next_sibling: SiblingLink::None,
            attached: ElixirAttachState::Detached,
        });
        Ok(idx)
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

    /// Append `child` to the tail of `parent`'s direct children in O(1), keeping `child`'s field.
    #[inline]
    pub(crate) fn append_child(
        &mut self,
        parent: NodeIndex,
        child: NodeIndex,
    ) -> Result<(), ParseError> {
        let field = self.get(child)?.field;
        self.append_child_with_field(parent, child, field)
    }

    /// Append `child` to the tail of `parent`'s direct children in O(1) with `field`.
    #[inline]
    pub(crate) fn append_child_with_field(
        &mut self,
        parent: NodeIndex,
        child: NodeIndex,
        field: Field,
    ) -> Result<(), ParseError> {
        let len = self.nodes.len();
        if parent == child {
            return Err(ParseError::InvalidTree(InvariantError::NodeOutOfBounds {
                index: u32::from(child),
                len,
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
        if child_slot.attached == ElixirAttachState::Attached {
            return Err(ParseError::InvalidTree(InvariantError::NodeOutOfBounds {
                index: u32::from(child),
                len,
            }));
        }
        child_slot.field = field;
        child_slot.next_sibling = SiblingLink::None;
        child_slot.attached = ElixirAttachState::Attached;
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

    /// Detach and return the first direct child of `parent` in O(1).
    #[inline]
    pub(crate) fn detach_first_child(
        &mut self,
        parent: NodeIndex,
    ) -> Result<SiblingLink, ParseError> {
        let len = self.nodes.len();
        let parent_pos = usize::try_from(u32::from(parent)).map_err(|_| ParseError::NodeIndexOverflow { index: usize::MAX })?;
        let Some(&parent_node) = self.nodes.get(parent_pos) else {
            return Err(ParseError::InvalidTree(InvariantError::NodeOutOfBounds {
                index: u32::from(parent),
                len,
            }));
        };
        let SiblingLink::Node(first_idx) = parent_node.first_child else {
            return Ok(SiblingLink::None);
        };
        let first_pos = usize::try_from(u32::from(first_idx)).map_err(|_| ParseError::NodeIndexOverflow { index: usize::MAX })?;
        let Some(first_slot) = self.nodes.get_mut(first_pos) else {
            return Err(ParseError::InvalidTree(InvariantError::NodeOutOfBounds {
                index: u32::from(first_idx),
                len,
            }));
        };
        let next = first_slot.next_sibling;
        first_slot.next_sibling = SiblingLink::None;
        first_slot.attached = ElixirAttachState::Detached;
        if let Some(parent_slot) = self.nodes.get_mut(parent_pos) {
            parent_slot.first_child = next;
            if next == SiblingLink::None {
                parent_slot.last_child = SiblingLink::None;
            }
        }
        Ok(SiblingLink::Node(first_idx))
    }

    /// Detach and return the last direct child of `parent`.
    #[inline]
    pub(crate) fn detach_last_child(
        &mut self,
        parent: NodeIndex,
    ) -> Result<SiblingLink, ParseError> {
        let len = self.nodes.len();
        let parent_pos = usize::try_from(u32::from(parent)).map_err(|_| ParseError::NodeIndexOverflow { index: usize::MAX })?;
        let Some(&parent_node) = self.nodes.get(parent_pos) else {
            return Err(ParseError::InvalidTree(InvariantError::NodeOutOfBounds {
                index: u32::from(parent),
                len,
            }));
        };
        let SiblingLink::Node(first_idx) = parent_node.first_child else {
            return Ok(SiblingLink::None);
        };
        let SiblingLink::Node(last_idx) = parent_node.last_child else {
            return Ok(SiblingLink::None);
        };
        if first_idx == last_idx {
            let last_pos = usize::try_from(u32::from(last_idx)).map_err(|_| ParseError::NodeIndexOverflow { index: usize::MAX })?;
            if let Some(slot) = self.nodes.get_mut(last_pos) {
                slot.next_sibling = SiblingLink::None;
                slot.attached = ElixirAttachState::Detached;
            }
            if let Some(parent_slot) = self.nodes.get_mut(parent_pos) {
                parent_slot.first_child = SiblingLink::None;
                parent_slot.last_child = SiblingLink::None;
            }
            return Ok(SiblingLink::Node(last_idx));
        }
        let mut cursor = first_idx;
        let mut steps = 0_usize;
        loop {
            if steps >= len {
                return Err(ParseError::InvalidTree(InvariantError::NodeOutOfBounds {
                    index: u32::from(cursor),
                    len,
                }));
            }
            steps = steps.saturating_add(1_usize);
            let next = self.get(cursor)?.next_sibling;
            if next == SiblingLink::Node(last_idx) {
                break;
            }
            let SiblingLink::Node(next_idx) = next else {
                return Err(ParseError::InvalidTree(InvariantError::NodeOutOfBounds {
                    index: u32::from(last_idx),
                    len,
                }));
            };
            cursor = next_idx;
        }
        let cursor_pos = usize::try_from(u32::from(cursor)).map_err(|_| ParseError::NodeIndexOverflow { index: usize::MAX })?;
        if let Some(prev_slot) = self.nodes.get_mut(cursor_pos) {
            prev_slot.next_sibling = SiblingLink::None;
        }
        let last_pos = usize::try_from(u32::from(last_idx)).map_err(|_| ParseError::NodeIndexOverflow { index: usize::MAX })?;
        if let Some(last_slot) = self.nodes.get_mut(last_pos) {
            last_slot.next_sibling = SiblingLink::None;
            last_slot.attached = ElixirAttachState::Detached;
        }
        if let Some(parent_slot) = self.nodes.get_mut(parent_pos) {
            parent_slot.last_child = SiblingLink::Node(cursor);
        }
        Ok(SiblingLink::Node(last_idx))
    }
}
