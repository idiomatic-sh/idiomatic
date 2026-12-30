//! Strictly iterative O(1)-call-stack bottom-up span propagation and flattener setup for [`DraftTreeArena`].

use crate::tree::errors::{ParseError, TreeInvariantError};
use crate::tree::schema::{DEFAULT_WALK_STACK_CAPACITY, NO_NODE, NodeIndex};
use crate::tree::types::NodeCount;

use super::types::{DraftLink, DraftSpanFrame, DraftTreeArena};

/// Sentinel [`DraftLink`] indicating no linked child, sibling, or pending root.
pub(super) const NO_DRAFT_LINK: DraftLink = DraftLink(NO_NODE);

/// Construct an out-of-bounds [`ParseError`] for draft link `index` against arena length `len`.
#[inline]
pub(super) fn out_of_bounds(index: DraftLink, len: NodeCount) -> ParseError {
    ParseError::InvalidTree(TreeInvariantError::NodeOutOfBounds {
        index: index.0,
        len: usize::from(len),
    })
}

/// Construct a cycle/duplicate-link [`ParseError`] for `(parent, child)` against arena length `len`.
#[inline]
pub(super) fn invalid_link(parent: DraftLink, child: DraftLink, len: NodeCount) -> ParseError {
    ParseError::InvalidTree(TreeInvariantError::InvalidSubtreeEnd {
        index: parent.0,
        subtree_end: child.0,
        node_count: usize::from(len),
    })
}

/// Checked conversion of a raw [`DraftLink`] into a validated [`NodeCount`] slot within `0..len`.
#[inline]
pub(super) fn raw_index_to_slot(raw: DraftLink, len: NodeCount) -> Result<NodeCount, ParseError> {
    let limit = usize::from(len);
    match usize::try_from(raw.0) {
        Ok(pos) if pos < limit => Ok(NodeCount::from(pos)),
        Ok(_) | Err(_) => Err(out_of_bounds(raw, len)),
    }
}

/// Strictly iterative O(1)-call-stack bottom-up span propagation widening every non-root
/// ancestor in `root`'s tree to cover all of its descendants.
pub(super) fn propagate_spans<K, F, M>(
    arena: &mut DraftTreeArena<K, F, M>,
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
    let Some(&root_node) = arena.nodes.get(usize::from(root_slot)) else {
        return Err(ParseError::EmptyTree);
    };
    if root_node.first_child == NO_DRAFT_LINK {
        return Ok(());
    }
    arena.span_stack.clear();
    if arena.span_stack.capacity() < DEFAULT_WALK_STACK_CAPACITY {
        arena
            .span_stack
            .reserve(DEFAULT_WALK_STACK_CAPACITY.saturating_sub(arena.span_stack.len()));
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
}

/// Initialize the iterative preorder flattener at `root`.
pub(super) fn begin_flatten<K, F, M>(
    arena: &mut DraftTreeArena<K, F, M>,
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
    if arena.flatten_stack.capacity() < DEFAULT_WALK_STACK_CAPACITY {
        arena
            .flatten_stack
            .reserve(DEFAULT_WALK_STACK_CAPACITY.saturating_sub(arena.flatten_stack.len()));
    }
    arena.pending_root = root_link;
    Ok(())
}
