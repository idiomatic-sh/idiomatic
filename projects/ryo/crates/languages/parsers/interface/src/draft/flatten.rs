//! Strictly iterative O(1)-call-stack bottom-up span propagation and preorder flattening for [`DraftTreeArena`].

use crate::tree::errors::ParseError;
use crate::tree::schema::{DEFAULT_WALK_STACK_CAPACITY, NO_NODE, NodeIndex};
use crate::tree::types::FlatTreeBuilder;

use super::service::{out_of_bounds, raw_index_to_usize};
use super::types::{DraftEmitted, DraftFlattenFrame, DraftSpanFrame, DraftTreeArena};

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
    let root_raw = u32::from(root);
    let len = arena.nodes.len();
    let Ok(root_pos) = raw_index_to_usize(root_raw, len) else {
        return Err(ParseError::EmptyTree);
    };
    let Some(&root_node) = arena.nodes.get(root_pos) else {
        return Err(ParseError::EmptyTree);
    };
    if root_node.first_child == NO_NODE {
        return Ok(());
    }
    arena.span_stack.clear();
    if arena.span_stack.capacity() < DEFAULT_WALK_STACK_CAPACITY {
        arena
            .span_stack
            .reserve(DEFAULT_WALK_STACK_CAPACITY.saturating_sub(arena.span_stack.len()));
    }
    arena.span_stack.push(DraftSpanFrame {
        idx: root_raw,
        next_child: root_node.first_child,
        min_start: root_node.start,
        max_end: root_node.end,
    });
    while let Some(top) = arena.span_stack.last_mut() {
        let child_raw = top.next_child;
        if child_raw == NO_NODE {
            let done_idx = top.idx;
            let done_start = top.min_start;
            let done_end = top.max_end;
            match arena.span_stack.pop() {
                Some(_) | None => {}
            }
            if done_idx != root_raw {
                let done_pos = raw_index_to_usize(done_idx, len)?;
                if let Some(slot) = arena.nodes.get_mut(done_pos) {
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
        let child_pos = raw_index_to_usize(child_raw, len)?;
        let &cnode = arena
            .nodes
            .get(child_pos)
            .ok_or_else(|| out_of_bounds(child_raw, len))?;
        top.next_child = cnode.next_sibling;
        if cnode.first_child == NO_NODE {
            if cnode.start < top.min_start {
                top.min_start = cnode.start;
            }
            if cnode.end > top.max_end {
                top.max_end = cnode.end;
            }
        } else {
            arena.span_stack.push(DraftSpanFrame {
                idx: child_raw,
                next_child: cnode.first_child,
                min_start: cnode.start,
                max_end: cnode.end,
            });
        }
    }
    Ok(())
}

/// Flatten the draft tree rooted at `root` directly into `builder` in strictly iterative preorder,
/// invoking `on_emit` once per emitted node in exact preorder.
pub(super) fn flatten_into_with<K, F, M, E>(
    arena: &mut DraftTreeArena<K, F, M>,
    root: NodeIndex,
    builder: &mut FlatTreeBuilder<K, F>,
    mut on_emit: impl FnMut(DraftEmitted<'_, K, F, M>) -> Result<(), E>,
) -> Result<(), E>
where
    K: Copy,
    F: Copy,
    M: Copy,
    E: From<ParseError>,
{
    let root_raw = u32::from(root);
    let len = arena.nodes.len();
    let Ok(root_pos) = raw_index_to_usize(root_raw, len) else {
        return Err(E::from(ParseError::EmptyTree));
    };
    let Some(&root_node) = arena.nodes.get(root_pos) else {
        return Err(E::from(ParseError::EmptyTree));
    };

    if root_node.first_child == NO_NODE {
        let root_flat = builder
            .push_leaf(root_node.kind, root_node.field, root_node.span())
            .map_err(E::from)?;
        on_emit(DraftEmitted {
            flat_index: root_flat,
            parent_index: root_flat,
            draft_index: root,
            node: &root_node,
        })?;
        return Ok(());
    }

    arena.flatten_stack.clear();
    if arena.flatten_stack.capacity() < DEFAULT_WALK_STACK_CAPACITY {
        arena
            .flatten_stack
            .reserve(DEFAULT_WALK_STACK_CAPACITY.saturating_sub(arena.flatten_stack.len()));
    }

    let root_handle = builder
        .open_node(root_node.kind, root_node.field, root_node.start)
        .map_err(E::from)?;
    on_emit(DraftEmitted {
        flat_index: root_handle.index(),
        parent_index: root_handle.index(),
        draft_index: root,
        node: &root_node,
    })?;
    arena.flatten_stack.push(DraftFlattenFrame {
        handle: root_handle,
        end: root_node.end,
        next_child: root_node.first_child,
    });

    while let Some(top) = arena.flatten_stack.last_mut() {
        let child_raw = top.next_child;
        if child_raw == NO_NODE {
            let done_handle = top.handle;
            let done_end = top.end;
            match arena.flatten_stack.pop() {
                Some(_) | None => {}
            }
            let closed = builder.close_node(done_handle, done_end).map_err(E::from)?;
            debug_assert_eq!(
                closed,
                done_handle.index(),
                "closing a branch node must return its opened preorder index"
            );
            continue;
        }
        let child_pos = raw_index_to_usize(child_raw, len).map_err(E::from)?;
        let &child = arena
            .nodes
            .get(child_pos)
            .ok_or_else(|| E::from(out_of_bounds(child_raw, len)))?;
        let child_draft_index = NodeIndex::try_from(child_raw).map_err(E::from)?;
        let parent_flat_index = top.handle.index();
        top.next_child = child.next_sibling;

        if child.first_child == NO_NODE {
            let leaf_flat = builder
                .push_leaf(child.kind, child.field, child.span())
                .map_err(E::from)?;
            on_emit(DraftEmitted {
                flat_index: leaf_flat,
                parent_index: parent_flat_index,
                draft_index: child_draft_index,
                node: &child,
            })?;
        } else {
            let child_handle = builder
                .open_node(child.kind, child.field, child.start)
                .map_err(E::from)?;
            on_emit(DraftEmitted {
                flat_index: child_handle.index(),
                parent_index: parent_flat_index,
                draft_index: child_draft_index,
                node: &child,
            })?;
            arena.flatten_stack.push(DraftFlattenFrame {
                handle: child_handle,
                end: child.end,
                next_child: child.first_child,
            });
        }
    }
    Ok(())
}
