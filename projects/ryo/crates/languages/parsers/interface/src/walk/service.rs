//! Measured strictly iterative O(1)-call-stack preorder traversal execution over [`FlatTree`].

use super::concepts::visitor::interface::VisitorServicePort;
use super::constants::{WALK_POINT, WALK_VALIDATED_POINT};
use super::errors::FlatWalkError;
use super::interface::WalkServicePort;
use super::types::{Control, Interest, LeaveDispatch, PendingLeave};
use crate::tree::errors::{InvariantError, SiblingPosition};
use crate::tree::schema::{DEFAULT_WALK_STACK_CAPACITY, NodeIndex};
use crate::tree::types::{FlatNode, FlatTree, LeafClass, NodeCount, ValidatedFlatTree};
use instrumentation::{Instruments, PointName};

/// Verify root structural invariants before beginning preorder traversal.
fn validate_walk_root<K, F>(nodes: &[FlatNode<K, F>]) -> Result<(), InvariantError>
where
    K: Copy,
    F: Copy,
{
    let Some(&root) = nodes.first() else {
        return Err(InvariantError::EmptyTree);
    };
    let Ok(total_index) = NodeIndex::try_from(nodes.len()) else {
        return Err(InvariantError::NodeCountOverflow { count: nodes.len() });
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
    Ok(())
}

/// Checked step metadata extracted for a single node during preorder traversal.
struct StepNode<K, F> {
    /// Checked compact preorder index of this node.
    index: NodeIndex,
    /// Borrowed node value copied out of the flat slice.
    node: FlatNode<K, F>,
    /// Next preorder cursor immediately after this node (`cursor + 1`).
    next_after_self: NodeCount,
    /// Checked exclusive `subtree_end` count.
    subtree_end: NodeCount,
}

/// Resolve and strictly validate the node and `subtree_end` bounds at `cursor`.
fn resolve_step_node<K, F>(
    nodes: &[FlatNode<K, F>],
    cursor: NodeCount,
    pending: &[PendingLeave],
) -> Result<StepNode<K, F>, InvariantError>
where
    K: Copy,
    F: Copy,
{
    let raw_cursor = usize::from(cursor);
    let Ok(index) = NodeIndex::try_from(raw_cursor) else {
        return Err(InvariantError::NodeCountOverflow { count: nodes.len() });
    };
    let Some(&node) = nodes.get(raw_cursor) else {
        return Err(InvariantError::NodeOutOfBounds {
            index: u32::from(index),
            len: nodes.len(),
        });
    };
    let raw_end = node.subtree_end();
    let Ok(subtree_end_count) = raw_end.to_count() else {
        return Err(InvariantError::InvalidSubtreeEnd {
            index: u32::from(index),
            subtree_end: u32::from(raw_end),
            node_count: nodes.len(),
        });
    };
    let subtree_end = usize::from(subtree_end_count);
    let Some(next_after_self) = raw_cursor.checked_add(1_usize) else {
        return Err(InvariantError::NodeCountOverflow { count: nodes.len() });
    };
    if subtree_end < next_after_self || subtree_end > nodes.len() {
        return Err(InvariantError::InvalidSubtreeEnd {
            index: u32::from(index),
            subtree_end: u32::from(raw_end),
            node_count: nodes.len(),
        });
    }
    if let Some(&top) = pending.last()
        && subtree_end > usize::from(top.end)
    {
        return Err(InvariantError::ChildEscapesParentSubtree {
            parent: u32::from(top.index),
            child: u32::from(index),
            parent_end: u32::from(top.end_index),
            child_end: u32::from(raw_end),
        });
    }
    Ok(StepNode {
        index,
        node,
        next_after_self: NodeCount::from(next_after_self),
        subtree_end: subtree_end_count,
    })
}

/// Measured flat preorder traversal service bound to one consumer visitor.
#[derive(Debug)]
pub(super) struct WalkService<'a, I, V> {
    /// Instrumentation recorder bound at construction.
    instruments: I,
    /// Consumer visitor bound at construction.
    visitor: &'a mut V,
}

impl<'a, I, V> WalkService<'a, I, V>
where
    I: Instruments,
{
    /// Construct the walk service bound to `instruments` and `visitor`.
    pub(super) const fn new(instruments: I, visitor: &'a mut V) -> Self {
        Self {
            instruments,
            visitor,
        }
    }
}

impl<I, K, F, V> WalkServicePort<K, F> for WalkService<'_, I, V>
where
    I: Instruments,
    K: Copy,
    F: Copy,
    V: VisitorServicePort<K, F>,
{
    type Error = V::Error;

    fn walk(&mut self, tree: FlatTree<'_, K, F>) -> Result<(), FlatWalkError<Self::Error>> {
        let instruments = self.instruments.clone();
        instruments.measure(PointName::from(WALK_POINT), || {
            let nodes = tree.as_slice();
            validate_walk_root(nodes)?;

            let mut pending: Vec<PendingLeave> = Vec::with_capacity(DEFAULT_WALK_STACK_CAPACITY);
            let mut cursor = NodeCount::from(0_usize);
            while usize::from(cursor) < nodes.len() || !pending.is_empty() {
                if let Some(&top) = pending.last()
                    && top.end <= cursor
                {
                    if let Some(done) = pending.pop()
                        && done.dispatch == LeaveDispatch::Notify
                    {
                        self.visitor.leave(done.index);
                    }
                    continue;
                }
                let step = resolve_step_node(nodes, cursor, pending.as_slice())?;
                let raw_end = step.node.subtree_end();
                let leaf = step.node.leaf_class(step.index);
                let kind = step.node.kind();
                let next_cursor = match self.visitor.interest(kind) {
                    Interest::SkipSubtree => step.subtree_end,
                    Interest::DescendOnly => match leaf {
                        LeafClass::Branch => {
                            pending.push(PendingLeave {
                                end: step.subtree_end,
                                end_index: raw_end,
                                index: step.index,
                                dispatch: LeaveDispatch::Silent,
                            });
                            step.next_after_self
                        }
                        LeafClass::Leaf => step.subtree_end,
                    },
                    Interest::AncestorsOnly => match leaf {
                        LeafClass::Leaf => step.subtree_end,
                        LeafClass::Branch => match self
                            .visitor
                            .enter_ancestor(step.index, kind)
                            .map_err(FlatWalkError::Visitor)?
                        {
                            Control::Descend => {
                                pending.push(PendingLeave {
                                    end: step.subtree_end,
                                    end_index: raw_end,
                                    index: step.index,
                                    dispatch: LeaveDispatch::Notify,
                                });
                                step.next_after_self
                            }
                            Control::SkipSubtree => step.subtree_end,
                        },
                    },
                    Interest::Visit => match leaf {
                        LeafClass::Leaf => {
                            self.visitor
                                .visit_leaf(step.index, step.node)
                                .map_err(FlatWalkError::Visitor)?;
                            step.subtree_end
                        }
                        LeafClass::Branch => match self
                            .visitor
                            .enter(step.index, step.node)
                            .map_err(FlatWalkError::Visitor)?
                        {
                            Control::Descend => {
                                pending.push(PendingLeave {
                                    end: step.subtree_end,
                                    end_index: raw_end,
                                    index: step.index,
                                    dispatch: LeaveDispatch::Notify,
                                });
                                step.next_after_self
                            }
                            Control::SkipSubtree => step.subtree_end,
                        },
                    },
                };
                cursor = next_cursor;
            }
            Ok(())
        })
    }

    fn walk_validated(
        &mut self,
        tree: ValidatedFlatTree<'_, K, F>,
    ) -> Result<(), FlatWalkError<Self::Error>> {
        let instruments = self.instruments.clone();
        instruments.measure(PointName::from(WALK_VALIDATED_POINT), || {
            let nodes = tree.as_slice();
            validate_walk_root(nodes)?;

            let mut pending: Vec<PendingLeave> = Vec::with_capacity(DEFAULT_WALK_STACK_CAPACITY);
            let mut cursor = NodeCount::from(0_usize);
            while usize::from(cursor) < nodes.len() || !pending.is_empty() {
                if let Some(&top) = pending.last()
                    && top.end <= cursor
                {
                    if let Some(done) = pending.pop()
                        && done.dispatch == LeaveDispatch::Notify
                    {
                        self.visitor.leave(done.index);
                    }
                    continue;
                }
                let step = resolve_step_node(nodes, cursor, pending.as_slice())?;
                let raw_end = step.node.subtree_end();
                let leaf = step.node.leaf_class(step.index);
                let kind = step.node.kind();
                let next_cursor = match self.visitor.interest(kind) {
                    Interest::SkipSubtree => step.subtree_end,
                    Interest::DescendOnly => match leaf {
                        LeafClass::Branch => {
                            pending.push(PendingLeave {
                                end: step.subtree_end,
                                end_index: raw_end,
                                index: step.index,
                                dispatch: LeaveDispatch::Silent,
                            });
                            step.next_after_self
                        }
                        LeafClass::Leaf => step.subtree_end,
                    },
                    Interest::AncestorsOnly => match leaf {
                        LeafClass::Leaf => step.subtree_end,
                        LeafClass::Branch => match self
                            .visitor
                            .enter_ancestor(step.index, kind)
                            .map_err(FlatWalkError::Visitor)?
                        {
                            Control::Descend => {
                                pending.push(PendingLeave {
                                    end: step.subtree_end,
                                    end_index: raw_end,
                                    index: step.index,
                                    dispatch: LeaveDispatch::Notify,
                                });
                                step.next_after_self
                            }
                            Control::SkipSubtree => step.subtree_end,
                        },
                    },
                    Interest::Visit => match leaf {
                        LeafClass::Leaf => {
                            self.visitor
                                .visit_leaf(step.index, step.node)
                                .map_err(FlatWalkError::Visitor)?;
                            step.subtree_end
                        }
                        LeafClass::Branch => match self
                            .visitor
                            .enter(step.index, step.node)
                            .map_err(FlatWalkError::Visitor)?
                        {
                            Control::Descend => {
                                pending.push(PendingLeave {
                                    end: step.subtree_end,
                                    end_index: raw_end,
                                    index: step.index,
                                    dispatch: LeaveDispatch::Notify,
                                });
                                step.next_after_self
                            }
                            Control::SkipSubtree => step.subtree_end,
                        },
                    },
                };
                cursor = next_cursor;
            }
            Ok(())
        })
    }
}
