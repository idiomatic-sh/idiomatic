//! Strictly iterative O(1)-call-stack preorder walker (`feature = "testing"`) and unit proofs.

use super::concepts::visitor::interface::VisitorServicePort;
use super::errors::FlatWalkError;
use super::types::{Control, Interest};
use crate::tree::errors::{InvariantError, SiblingPosition};
#[cfg(test)]
use crate::tree::schema::{SOURCE_OFFSET_ZERO, SourceOffset};
use crate::tree::schema::{DEFAULT_WALK_STACK_CAPACITY, NodeIndex};
#[cfg(test)]
use crate::tree::types::{FlatNodeParts, SourceSpan};
use crate::tree::types::{FlatNode, FlatTree, LeafClass, NodeCount};

/// Whether popping an active ancestor frame invokes `visitor.leave`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LeaveDispatch {
    /// Invoke `visitor.leave(index)` when this ancestor's subtree finishes.
    Notify,
    /// Enforce child subtree-containment bounds only without invoking `visitor.leave`.
    Silent,
}

/// Active ancestor awaiting subtree completion when preorder index reaches `end`.
#[derive(Clone, Copy)]
struct PendingLeave {
    /// Exclusive preorder subtree-end count at which this ancestor finishes.
    end: NodeCount,
    /// Compact exclusive preorder `subtree_end` index for error diagnostics.
    end_index: NodeIndex,
    /// Preorder node index passed to `visitor.leave` when `dispatch == LeaveDispatch::Notify`.
    index: NodeIndex,
    /// Whether completing this ancestor emits `visitor.leave`.
    dispatch: LeaveDispatch,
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
    Ok(())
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
    let raw_end = node.subtree_end;
    let Ok(subtree_end) = usize::try_from(u32::from(raw_end)) else {
        return Err(InvariantError::InvalidSubtreeEnd {
            index: u32::from(index),
            subtree_end: u32::from(raw_end),
            node_count: nodes.len(),
        });
    };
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
        subtree_end: NodeCount::from(subtree_end),
    })
}

/// Strictly iterative O(1)-call-stack preorder traversal over `tree`.
///
/// # Errors
/// Returns [`FlatWalkError`] when structural invariants fail or `visitor` aborts.
pub fn walk_flat_tree<K, F, V>(
    tree: FlatTree<'_, K, F>,
    visitor: &mut V,
) -> Result<(), FlatWalkError<V::Error>>
where
    K: Copy,
    F: Copy,
    V: VisitorServicePort<K, F>,
{
    let nodes = tree.nodes;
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
                visitor.leave(done.index);
            }
            continue;
        }
        let step = resolve_step_node(nodes, cursor, pending.as_slice())?;
        let raw_end = step.node.subtree_end;
        let leaf = if usize::from(step.subtree_end) > usize::from(step.next_after_self) {
            LeafClass::Branch
        } else {
            LeafClass::Leaf
        };
        let kind = step.node.kind;
        let next_cursor = match visitor.interest(kind) {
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
                LeafClass::Branch => match visitor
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
                    visitor
                        .visit_leaf(step.index, step.node)
                        .map_err(FlatWalkError::Visitor)?;
                    step.subtree_end
                }
                LeafClass::Branch => match visitor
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
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum WalkKind {
    Doc,
    Atom,
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum WalkField {
    None,
}

#[cfg(test)]
struct CountingVisitor {
    entered: usize,
    leaves: usize,
    left: usize,
}

#[cfg(test)]
impl VisitorServicePort<WalkKind, WalkField> for CountingVisitor {
    type Error = ();

    fn interest(&self, _kind: WalkKind) -> Interest {
        Interest::Visit
    }

    fn enter(
        &mut self,
        _index: NodeIndex,
        _node: FlatNode<WalkKind, WalkField>,
    ) -> Result<Control, Self::Error> {
        self.entered += 1_usize;
        Ok(Control::Descend)
    }

    fn enter_ancestor(
        &mut self,
        _index: NodeIndex,
        _kind: WalkKind,
    ) -> Result<Control, Self::Error> {
        Ok(Control::Descend)
    }

    fn visit_leaf(
        &mut self,
        _index: NodeIndex,
        _node: FlatNode<WalkKind, WalkField>,
    ) -> Result<(), Self::Error> {
        self.leaves += 1_usize;
        Ok(())
    }

    fn leave(&mut self, _index: NodeIndex) {
        self.left += 1_usize;
    }
}

#[test]
fn walk_flat_tree_visits_branch_and_leaf_with_balanced_leave() {
    let nodes = [
        FlatNode::from(FlatNodeParts {
            kind: WalkKind::Doc,
            field: WalkField::None,
            span: SourceSpan {
                start: SOURCE_OFFSET_ZERO,
                end: SourceOffset::from(2_u32),
            },
            subtree_end: NodeIndex::try_from(2_u32).expect("idx"),
            sibling_position: SiblingPosition::Only,
        }),
        FlatNode::from(FlatNodeParts {
            kind: WalkKind::Atom,
            field: WalkField::None,
            span: SourceSpan {
                start: SOURCE_OFFSET_ZERO,
                end: SourceOffset::from(2_u32),
            },
            subtree_end: NodeIndex::try_from(2_u32).expect("idx"),
            sibling_position: SiblingPosition::Only,
        }),
    ];
    let mut visitor = CountingVisitor {
        entered: 0_usize,
        leaves: 0_usize,
        left: 0_usize,
    };
    assert_eq!(
        walk_flat_tree(FlatTree::from(nodes.as_slice()), &mut visitor),
        Ok(())
    );
    assert_eq!((visitor.entered, visitor.leaves, visitor.left), (1, 1, 1));
}
