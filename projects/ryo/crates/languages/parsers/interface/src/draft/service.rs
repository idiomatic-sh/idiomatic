//! Measured draft-arena service operating over passive [`TreeArena`] and [`ArenaDraftNode`] buffers.

use super::constants::{
    FLATTEN_ARENA_POINT, NO_DRAFT_LINK, PROPAGATE_SPANS_POINT, UPDATE_NODE_POINT,
};
use super::interface::DraftServicePort;
use super::types::{
    ArenaDraftNode, AttachState, DraftFlattenFrame, DraftLink, DraftSpanFrame, Emitted,
    FlattenStep, FlattenTarget, TreeArena,
};
use crate::tree::errors::{InvariantError, ParseError};
use crate::tree::interface::TreeServicePort;
use crate::tree::schema::{DEFAULT_WALK_STACK_CAPACITY, NodeIndex, SourceOffset};
use crate::tree::types::{BufferCapacity, NodeCount, SiblingLink, SourceSpan};
use instrumentation::{Instruments, PointName};

/// Construct an out-of-bounds [`ParseError`] for draft link `index` against arena length `len`.
#[inline]
fn out_of_bounds(index: DraftLink, len: NodeCount) -> ParseError {
    ParseError::InvalidTree(InvariantError::NodeOutOfBounds {
        index: index.0,
        len: usize::from(len),
    })
}

/// Construct a cycle/duplicate-link [`ParseError`] for `(parent, child)` against arena length `len`.
#[inline]
fn invalid_link(parent: DraftLink, child: DraftLink, len: NodeCount) -> ParseError {
    ParseError::InvalidTree(InvariantError::InvalidSubtreeEnd {
        index: parent.0,
        subtree_end: child.0,
        node_count: usize::from(len),
    })
}

/// Checked conversion of a raw [`DraftLink`] into a validated [`NodeCount`] slot within `0..len`.
#[inline]
fn raw_index_to_slot(raw: DraftLink, len: NodeCount) -> Result<NodeCount, ParseError> {
    let limit = usize::from(len);
    match usize::try_from(raw.0) {
        Ok(pos) if pos < limit => Ok(NodeCount::from(pos)),
        Ok(_) | Err(_) => Err(out_of_bounds(raw, len)),
    }
}

/// Measured draft-arena span-propagation and flattening service.
#[derive(Clone, Debug)]
pub(super) struct DraftService<I, T> {
    /// Instrumentation recorder bound at construction.
    instruments: I,
    /// Tree service used to emit flat nodes during preorder flattening.
    tree: T,
}

impl<I, T> DraftService<I, T>
where
    I: Instruments,
    T: TreeServicePort,
{
    /// Construct the draft service bound to `instruments` and `tree`.
    pub(super) const fn new(instruments: I, tree: T) -> Self {
        Self { instruments, tree }
    }
}

impl<I, T> DraftServicePort for DraftService<I, T>
where
    I: Instruments,
    T: TreeServicePort,
{
    #[inline]
    fn empty_arena<K: Copy, F: Copy, M: Copy>(&self) -> TreeArena<K, F, M> {
        TreeArena {
            nodes: Vec::new(),
            flatten_stack: Vec::new(),
            span_stack: Vec::new(),
            pending_root: NO_DRAFT_LINK,
        }
    }

    #[inline]
    fn reserve<K: Copy, F: Copy, M: Copy>(
        &self,
        arena: &mut TreeArena<K, F, M>,
        min_capacity: BufferCapacity,
    ) {
        let target = usize::from(min_capacity);
        if arena.nodes.capacity() < target {
            arena
                .nodes
                .reserve(target.saturating_sub(arena.nodes.len()));
        }
    }

    #[inline]
    fn release_scratch<K: Copy, F: Copy, M: Copy>(
        &self,
        arena: &mut TreeArena<K, F, M>,
        max_node_cap: BufferCapacity,
        max_stack_cap: BufferCapacity,
    ) {
        let node_limit = usize::from(max_node_cap);
        arena.nodes.clear();
        if arena.nodes.capacity() > node_limit {
            arena.nodes.shrink_to(node_limit);
        }
        let stack_limit = usize::from(max_stack_cap);
        arena.flatten_stack.clear();
        if arena.flatten_stack.capacity() > stack_limit {
            arena.flatten_stack.shrink_to(stack_limit);
        }
        arena.span_stack.clear();
        if arena.span_stack.capacity() > stack_limit {
            arena.span_stack.shrink_to(stack_limit);
        }
        arena.pending_root = NO_DRAFT_LINK;
    }

    #[inline]
    fn alloc<K, F, M>(
        &self,
        arena: &mut TreeArena<K, F, M>,
        kind: K,
        field: F,
        span: SourceSpan,
        meta: M,
    ) -> Result<NodeIndex, ParseError>
    where
        K: Copy,
        F: Copy,
        M: Copy,
    {
        let index = NodeIndex::try_from(arena.nodes.len())?;
        arena.nodes.push(ArenaDraftNode {
            start: span.start,
            end: span.end,
            first_child: NO_DRAFT_LINK,
            last_child: NO_DRAFT_LINK,
            next_sibling: NO_DRAFT_LINK,
            kind,
            field,
            attached: AttachState::Detached,
            meta,
        });
        Ok(index)
    }

    #[inline]
    fn get_mut<'a, K, F, M>(
        &self,
        arena: &'a mut TreeArena<K, F, M>,
        index: NodeIndex,
    ) -> Result<&'a mut ArenaDraftNode<K, F, M>, ParseError>
    where
        K: Copy,
        F: Copy,
        M: Copy,
    {
        let len = NodeCount::from(arena.nodes.len());
        let raw = DraftLink::from(u32::from(index));
        let Ok(slot) = index.to_count() else {
            return Err(out_of_bounds(raw, len));
        };
        arena
            .nodes
            .get_mut(usize::from(slot))
            .ok_or_else(|| out_of_bounds(raw, len))
    }

    #[inline]
    fn meta_mut<'a, K, F, M>(&self, node: &'a mut ArenaDraftNode<K, F, M>) -> &'a mut M
    where
        K: Copy,
        F: Copy,
        M: Copy,
    {
        &mut node.meta
    }

    #[inline]
    fn set_node_kind<K, F, M>(&self, node: &mut ArenaDraftNode<K, F, M>, kind: K)
    where
        K: Copy,
        F: Copy,
        M: Copy,
    {
        node.kind = kind;
    }

    #[inline]
    fn set_node_field<K, F, M>(&self, node: &mut ArenaDraftNode<K, F, M>, field: F)
    where
        K: Copy,
        F: Copy,
        M: Copy,
    {
        node.field = field;
    }

    #[inline]
    fn set_node_meta<K, F, M>(&self, node: &mut ArenaDraftNode<K, F, M>, meta: M)
    where
        K: Copy,
        F: Copy,
        M: Copy,
    {
        node.meta = meta;
    }

    #[inline]
    fn set_node_start<K, F, M>(&self, node: &mut ArenaDraftNode<K, F, M>, start: SourceOffset)
    where
        K: Copy,
        F: Copy,
        M: Copy,
    {
        node.start = start;
    }

    #[inline]
    fn set_node_end<K, F, M>(&self, node: &mut ArenaDraftNode<K, F, M>, end: SourceOffset)
    where
        K: Copy,
        F: Copy,
        M: Copy,
    {
        node.end = end;
    }

    #[inline]
    fn set_node_span<K, F, M>(&self, node: &mut ArenaDraftNode<K, F, M>, span: SourceSpan)
    where
        K: Copy,
        F: Copy,
        M: Copy,
    {
        node.start = span.start;
        node.end = span.end;
    }

    fn update_draft_node<K, F, M>(
        &self,
        node: &mut ArenaDraftNode<K, F, M>,
        kind: K,
        field: F,
        span: SourceSpan,
    ) where
        K: Copy,
        F: Copy,
        M: Copy,
    {
        self.instruments
            .measure(PointName::from(UPDATE_NODE_POINT), || {
                node.kind = kind;
                node.field = field;
                node.start = span.start;
                node.end = span.end;
            });
    }

    #[inline]
    fn expand_span<K, F, M>(
        &self,
        arena: &mut TreeArena<K, F, M>,
        index: NodeIndex,
        span: SourceSpan,
    ) -> Result<(), ParseError>
    where
        K: Copy,
        F: Copy,
        M: Copy,
    {
        let node = self.get_mut(arena, index)?;
        if span.start < node.start {
            node.start = span.start;
        }
        if span.end > node.end {
            node.end = span.end;
        }
        Ok(())
    }

    #[inline]
    fn expand_end<K, F, M>(
        &self,
        arena: &mut TreeArena<K, F, M>,
        index: NodeIndex,
        end: SourceOffset,
    ) -> Result<(), ParseError>
    where
        K: Copy,
        F: Copy,
        M: Copy,
    {
        let node = self.get_mut(arena, index)?;
        if end > node.end {
            node.end = end;
        }
        Ok(())
    }

    #[inline]
    fn append_child<K, F, M>(
        &self,
        arena: &mut TreeArena<K, F, M>,
        parent: NodeIndex,
        child: NodeIndex,
    ) -> Result<(), ParseError>
    where
        K: Copy,
        F: Copy,
        M: Copy,
    {
        let existing_field = arena.get(child)?.field();
        self.append_child_with_field(arena, parent, child, existing_field)
    }

    fn append_child_with_field<K, F, M>(
        &self,
        arena: &mut TreeArena<K, F, M>,
        parent: NodeIndex,
        child: NodeIndex,
        field: F,
    ) -> Result<(), ParseError>
    where
        K: Copy,
        F: Copy,
        M: Copy,
    {
        let len = NodeCount::from(arena.nodes.len());
        let parent_link = DraftLink::from(u32::from(parent));
        let child_link = DraftLink::from(u32::from(child));
        if parent == child {
            return Err(invalid_link(parent_link, child_link, len));
        }
        let parent_slot = raw_index_to_slot(parent_link, len)?;
        let child_slot = raw_index_to_slot(child_link, len)?;
        let cnode = arena
            .nodes
            .get_mut(usize::from(child_slot))
            .ok_or_else(|| out_of_bounds(child_link, len))?;
        if cnode.attached == AttachState::Attached {
            return Err(invalid_link(parent_link, child_link, len));
        }
        cnode.field = field;
        cnode.next_sibling = NO_DRAFT_LINK;
        cnode.attached = AttachState::Attached;
        let (child_start, child_end) = (cnode.start, cnode.end);

        let pnode = arena
            .nodes
            .get_mut(usize::from(parent_slot))
            .ok_or_else(|| out_of_bounds(parent_link, len))?;
        if child_start < pnode.start {
            pnode.start = child_start;
        }
        if child_end > pnode.end {
            pnode.end = child_end;
        }
        let prev_tail = pnode.last_child;
        if pnode.first_child == NO_DRAFT_LINK {
            pnode.first_child = child_link;
        }
        pnode.last_child = child_link;

        if prev_tail != NO_DRAFT_LINK {
            if prev_tail == child_link {
                return Err(invalid_link(parent_link, child_link, len));
            }
            let tail_slot = raw_index_to_slot(prev_tail, len)?;
            let tail = arena
                .nodes
                .get_mut(usize::from(tail_slot))
                .ok_or_else(|| out_of_bounds(prev_tail, len))?;
            tail.next_sibling = child_link;
        }
        Ok(())
    }

    fn detach_first_child<K, F, M>(
        &self,
        arena: &mut TreeArena<K, F, M>,
        parent: NodeIndex,
    ) -> Result<SiblingLink, ParseError>
    where
        K: Copy,
        F: Copy,
        M: Copy,
    {
        let len = NodeCount::from(arena.nodes.len());
        let parent_link = DraftLink::from(u32::from(parent));
        let parent_slot = raw_index_to_slot(parent_link, len)?;
        let first_link = arena
            .nodes
            .get(usize::from(parent_slot))
            .ok_or_else(|| out_of_bounds(parent_link, len))?
            .first_child;
        if first_link == NO_DRAFT_LINK {
            return Ok(SiblingLink::None);
        }
        let first_slot = raw_index_to_slot(first_link, len)?;
        let child = arena
            .nodes
            .get_mut(usize::from(first_slot))
            .ok_or_else(|| out_of_bounds(first_link, len))?;
        let next_link = child.next_sibling;
        child.next_sibling = NO_DRAFT_LINK;
        child.attached = AttachState::Detached;
        if let Some(pnode) = arena.nodes.get_mut(usize::from(parent_slot)) {
            pnode.first_child = next_link;
            if next_link == NO_DRAFT_LINK {
                pnode.last_child = NO_DRAFT_LINK;
            }
        }
        Ok(SiblingLink::Node(NodeIndex::try_from(u32::from(
            first_link,
        ))?))
    }

    fn detach_last_child<K, F, M>(
        &self,
        arena: &mut TreeArena<K, F, M>,
        parent: NodeIndex,
    ) -> Result<SiblingLink, ParseError>
    where
        K: Copy,
        F: Copy,
        M: Copy,
    {
        let len = NodeCount::from(arena.nodes.len());
        let parent_link = DraftLink::from(u32::from(parent));
        let parent_slot = raw_index_to_slot(parent_link, len)?;
        let first_link = arena
            .nodes
            .get(usize::from(parent_slot))
            .ok_or_else(|| out_of_bounds(parent_link, len))?
            .first_child;
        if first_link == NO_DRAFT_LINK {
            return Ok(SiblingLink::None);
        }
        let mut prev_link = NO_DRAFT_LINK;
        let mut cur_link = first_link;
        loop {
            let cur_slot = raw_index_to_slot(cur_link, len)?;
            let next_link = arena
                .nodes
                .get(usize::from(cur_slot))
                .ok_or_else(|| out_of_bounds(cur_link, len))?
                .next_sibling;
            if next_link == NO_DRAFT_LINK {
                break;
            }
            prev_link = cur_link;
            cur_link = next_link;
        }
        let cur_slot = raw_index_to_slot(cur_link, len)?;
        if let Some(child) = arena.nodes.get_mut(usize::from(cur_slot)) {
            child.next_sibling = NO_DRAFT_LINK;
            child.attached = AttachState::Detached;
        }
        if prev_link == NO_DRAFT_LINK {
            if let Some(pnode) = arena.nodes.get_mut(usize::from(parent_slot)) {
                pnode.first_child = NO_DRAFT_LINK;
                pnode.last_child = NO_DRAFT_LINK;
            }
        } else {
            let prev_slot = raw_index_to_slot(prev_link, len)?;
            if let Some(prev) = arena.nodes.get_mut(usize::from(prev_slot)) {
                prev.next_sibling = NO_DRAFT_LINK;
            }
            if let Some(pnode) = arena.nodes.get_mut(usize::from(parent_slot)) {
                pnode.last_child = prev_link;
            }
        }
        Ok(SiblingLink::Node(NodeIndex::try_from(u32::from(cur_link))?))
    }

    fn propagate_arena_spans<K, F, M>(
        &self,
        arena: &mut TreeArena<K, F, M>,
        root: NodeIndex,
    ) -> Result<(), ParseError>
    where
        K: Copy,
        F: Copy,
        M: Copy,
    {
        self.instruments
            .measure(PointName::from(PROPAGATE_SPANS_POINT), || {
                let root_link = DraftLink::from(u32::from(root));
                let len = NodeCount::from(arena.nodes.len());
                let Ok(root_slot) = raw_index_to_slot(root_link, len) else {
                    return Err(ParseError::EmptyTree);
                };
                let Some(&root_node) = arena.nodes.get(usize::from(root_slot)) else {
                    return Err(ParseError::EmptyTree);
                };
                if root_node.first_child == NO_DRAFT_LINK {
                    return Ok(());
                }
                arena.span_stack.clear();
                if arena.span_stack.capacity() > DEFAULT_WALK_STACK_CAPACITY {
                    arena.span_stack.shrink_to(DEFAULT_WALK_STACK_CAPACITY);
                }
                if arena.span_stack.capacity() < DEFAULT_WALK_STACK_CAPACITY {
                    arena.span_stack.reserve(
                        DEFAULT_WALK_STACK_CAPACITY.saturating_sub(arena.span_stack.len()),
                    );
                }
                arena.span_stack.push(DraftSpanFrame {
                    idx: root_link,
                    next_child: root_node.first_child,
                    min_start: root_node.start,
                    max_end: root_node.end,
                });
                while let Some(top) = arena.span_stack.last_mut() {
                    let child_link = top.next_child;
                    if child_link == NO_DRAFT_LINK {
                        let done_idx = top.idx;
                        let done_start = top.min_start;
                        let done_end = top.max_end;
                        match arena.span_stack.pop() {
                            Some(_) | None => {}
                        }
                        if done_idx != root_link {
                            let done_slot = raw_index_to_slot(done_idx, len)?;
                            if let Some(slot) = arena.nodes.get_mut(usize::from(done_slot)) {
                                slot.start = done_start;
                                slot.end = done_end;
                            }
                        }
                        if let Some(parent) = arena.span_stack.last_mut() {
                            if done_start < parent.min_start {
                                parent.min_start = done_start;
                            }
                            if done_end > parent.max_end {
                                parent.max_end = done_end;
                            }
                        }
                        continue;
                    }
                    let child_slot = raw_index_to_slot(child_link, len)?;
                    let &cnode = arena
                        .nodes
                        .get(usize::from(child_slot))
                        .ok_or_else(|| out_of_bounds(child_link, len))?;
                    top.next_child = cnode.next_sibling;
                    if cnode.first_child == NO_DRAFT_LINK {
                        if cnode.start < top.min_start {
                            top.min_start = cnode.start;
                        }
                        if cnode.end > top.max_end {
                            top.max_end = cnode.end;
                        }
                    } else {
                        arena.span_stack.push(DraftSpanFrame {
                            idx: child_link,
                            next_child: cnode.first_child,
                            min_start: cnode.start,
                            max_end: cnode.end,
                        });
                    }
                }
                Ok(())
            })
    }

    fn begin_flatten<K, F, M>(
        &self,
        arena: &mut TreeArena<K, F, M>,
        root: NodeIndex,
    ) -> Result<(), ParseError>
    where
        K: Copy,
        F: Copy,
        M: Copy,
    {
        let root_link = DraftLink::from(u32::from(root));
        let len = NodeCount::from(arena.nodes.len());
        let Ok(root_slot) = raw_index_to_slot(root_link, len) else {
            return Err(ParseError::EmptyTree);
        };
        if arena.nodes.get(usize::from(root_slot)).is_none() {
            return Err(ParseError::EmptyTree);
        }
        arena.flatten_stack.clear();
        if arena.flatten_stack.capacity() > DEFAULT_WALK_STACK_CAPACITY {
            arena.flatten_stack.shrink_to(DEFAULT_WALK_STACK_CAPACITY);
        }
        if arena.flatten_stack.capacity() < DEFAULT_WALK_STACK_CAPACITY {
            arena
                .flatten_stack
                .reserve(DEFAULT_WALK_STACK_CAPACITY.saturating_sub(arena.flatten_stack.len()));
        }
        arena.pending_root = root_link;
        Ok(())
    }

    fn step_flatten<K, F, M>(
        &self,
        target: &mut FlattenTarget<'_, K, F, M>,
    ) -> Result<FlattenStep<K, F, M>, ParseError>
    where
        K: Copy,
        F: Copy,
        M: Copy,
    {
        let len = NodeCount::from(target.arena.nodes.len());
        if target.arena.pending_root != NO_DRAFT_LINK {
            let root_link = target.arena.pending_root;
            target.arena.pending_root = NO_DRAFT_LINK;
            let root_index = NodeIndex::try_from(u32::from(root_link))?;
            let Ok(root_slot) = raw_index_to_slot(root_link, len) else {
                return Err(ParseError::EmptyTree);
            };
            let Some(&root_node) = target.arena.nodes.get(usize::from(root_slot)) else {
                return Err(ParseError::EmptyTree);
            };
            if root_node.first_child == NO_DRAFT_LINK {
                let root_flat = self.tree.push_leaf(
                    target.builder,
                    root_node.kind,
                    root_node.field,
                    root_node.span(),
                )?;
                return Ok(FlattenStep::Emitted(Emitted {
                    flat_index: root_flat,
                    parent_index: root_flat,
                    draft_index: root_index,
                    node: root_node,
                }));
            }
            let root_handle = self.tree.open_node(
                target.builder,
                root_node.kind,
                root_node.field,
                root_node.start,
            )?;
            target.arena.flatten_stack.push(DraftFlattenFrame {
                handle: root_handle,
                end: root_node.end,
                next_child: root_node.first_child,
            });
            return Ok(FlattenStep::Emitted(Emitted {
                flat_index: root_handle.index(),
                parent_index: root_handle.index(),
                draft_index: root_index,
                node: root_node,
            }));
        }

        while let Some(top) = target.arena.flatten_stack.last_mut() {
            let child_link = top.next_child;
            if child_link == NO_DRAFT_LINK {
                let done_handle = top.handle;
                let done_end = top.end;
                match target.arena.flatten_stack.pop() {
                    Some(_) | None => {}
                }
                let closed = self
                    .tree
                    .close_node(target.builder, done_handle, done_end)?;
                debug_assert_eq!(
                    closed,
                    done_handle.index(),
                    "closing a branch node must return its opened preorder index"
                );
                continue;
            }
            let child_slot = raw_index_to_slot(child_link, len)?;
            let &child = target
                .arena
                .nodes
                .get(usize::from(child_slot))
                .ok_or_else(|| out_of_bounds(child_link, len))?;
            let child_draft_index = NodeIndex::try_from(u32::from(child_link))?;
            let parent_flat_index = top.handle.index();
            top.next_child = child.next_sibling;

            if child.first_child == NO_DRAFT_LINK {
                let leaf_flat =
                    self.tree
                        .push_leaf(target.builder, child.kind, child.field, child.span())?;
                return Ok(FlattenStep::Emitted(Emitted {
                    flat_index: leaf_flat,
                    parent_index: parent_flat_index,
                    draft_index: child_draft_index,
                    node: child,
                }));
            }
            let child_handle =
                self.tree
                    .open_node(target.builder, child.kind, child.field, child.start)?;
            target.arena.flatten_stack.push(DraftFlattenFrame {
                handle: child_handle,
                end: child.end,
                next_child: child.first_child,
            });
            return Ok(FlattenStep::Emitted(Emitted {
                flat_index: child_handle.index(),
                parent_index: parent_flat_index,
                draft_index: child_draft_index,
                node: child,
            }));
        }

        Ok(FlattenStep::Done)
    }

    fn flatten_arena<K: Copy, F: Copy, M: Copy>(
        &self,
        root: NodeIndex,
        target: &mut FlattenTarget<'_, K, F, M>,
    ) -> Result<(), ParseError> {
        self.instruments
            .measure(PointName::from(FLATTEN_ARENA_POINT), || {
                self.begin_flatten(target.arena, root)?;
                let len = NodeCount::from(target.arena.nodes.len());
                let root_link = target.arena.pending_root;
                target.arena.pending_root = NO_DRAFT_LINK;
                let Ok(root_slot) = raw_index_to_slot(root_link, len) else {
                    return Err(ParseError::EmptyTree);
                };
                let Some(&root_node) = target.arena.nodes.get(usize::from(root_slot)) else {
                    return Err(ParseError::EmptyTree);
                };
                if root_node.first_child == NO_DRAFT_LINK {
                    let root_flat = self.tree.push_leaf(
                        target.builder,
                        root_node.kind,
                        root_node.field,
                        root_node.span(),
                    )?;
                    debug_assert_eq!(root_flat, NodeIndex::ROOT, "single-leaf root lands at ROOT");
                    return Ok(());
                }
                let root_handle = self.tree.open_node(
                    target.builder,
                    root_node.kind,
                    root_node.field,
                    root_node.start,
                )?;
                target.arena.flatten_stack.push(DraftFlattenFrame {
                    handle: root_handle,
                    end: root_node.end,
                    next_child: root_node.first_child,
                });
                while let Some(top) = target.arena.flatten_stack.last_mut() {
                    let child_link = top.next_child;
                    if child_link == NO_DRAFT_LINK {
                        let (done_handle, done_end) = (top.handle, top.end);
                        if target.arena.flatten_stack.pop().is_some() {
                            let closed =
                                self.tree
                                    .close_node(target.builder, done_handle, done_end)?;
                            debug_assert_eq!(closed, done_handle.index(), "closed handle matches");
                        }
                        continue;
                    }
                    let child_slot = raw_index_to_slot(child_link, len)?;
                    let &child = target
                        .arena
                        .nodes
                        .get(usize::from(child_slot))
                        .ok_or_else(|| out_of_bounds(child_link, len))?;
                    top.next_child = child.next_sibling;
                    if child.first_child == NO_DRAFT_LINK {
                        let leaf_flat = self.tree.push_leaf(
                            target.builder,
                            child.kind,
                            child.field,
                            child.span(),
                        )?;
                        debug_assert!(leaf_flat >= top.handle.index(), "leaf follows parent");
                    } else {
                        let child_handle = self.tree.open_node(
                            target.builder,
                            child.kind,
                            child.field,
                            child.start,
                        )?;
                        target.arena.flatten_stack.push(DraftFlattenFrame {
                            handle: child_handle,
                            end: child.end,
                            next_child: child.first_child,
                        });
                    }
                }
                Ok(())
            })
    }
}
