//! Strictly iterative O(1)-call-stack preorder traversal execution over [`FlatTree`].

use super::errors::FlatWalkError;
use super::interface::FlatVisitorServicePort;
use super::types::{FlatPreorderWalk, LeaveDispatch, PendingLeave, WalkControl, WalkInterest};
use crate::tree::constants as tree_constants;
use crate::tree::errors::TreeInvariantError;
use crate::tree::schema::{DEFAULT_WALK_STACK_CAPACITY, NodeIndex};
use crate::tree::types::{
    FlatNode, FlatTree, LeafClass, NodeCount, SiblingPosition, ValidatedFlatTree,
};

/// Verify root structural invariants before beginning preorder traversal.
fn validate_walk_root<K, F>(nodes: &[FlatNode<K, F>]) -> Result<(), TreeInvariantError>
where
    K: Copy,
    F: Copy,
{
    let Some(&root) = nodes.first() else {
        return Err(TreeInvariantError::EmptyTree);
    };
    let Ok(total_index) = NodeIndex::try_from(nodes.len()) else {
        return Err(TreeInvariantError::NodeCountOverflow { count: nodes.len() });
    };
    if root.subtree_end() != total_index {
        return Err(TreeInvariantError::RootSubtreeMismatch {
            expected_end: u32::from(total_index),
            actual_end: u32::from(root.subtree_end()),
        });
    }
    if root.sibling_position() != SiblingPosition::Only {
        return Err(TreeInvariantError::RootHasSiblings {
            position: tree_constants::sibling_position_label(root.sibling_position()),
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
) -> Result<StepNode<K, F>, TreeInvariantError>
where
    K: Copy,
    F: Copy,
{
    let raw_cursor = usize::from(cursor);
    let Ok(index) = NodeIndex::try_from(raw_cursor) else {
        return Err(TreeInvariantError::NodeCountOverflow { count: nodes.len() });
    };
    let Some(&node) = nodes.get(raw_cursor) else {
        return Err(TreeInvariantError::NodeOutOfBounds {
            index: u32::from(index),
            len: nodes.len(),
        });
    };
    let raw_end = node.subtree_end();
    let Ok(subtree_end) = tree_constants::node_index_to_usize(raw_end) else {
        return Err(TreeInvariantError::InvalidSubtreeEnd {
            index: u32::from(index),
            subtree_end: u32::from(raw_end),
            node_count: nodes.len(),
        });
    };
    let Some(next_after_self) = raw_cursor.checked_add(1_usize) else {
        return Err(TreeInvariantError::NodeCountOverflow { count: nodes.len() });
    };
    if subtree_end < next_after_self || subtree_end > nodes.len() {
        return Err(TreeInvariantError::InvalidSubtreeEnd {
            index: u32::from(index),
            subtree_end: u32::from(raw_end),
            node_count: nodes.len(),
        });
    }
    if let Some(&top) = pending.last()
        && subtree_end > usize::from(top.end)
    {
        return Err(TreeInvariantError::ChildEscapesParentSubtree {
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

impl<'a, K, F, V> FlatPreorderWalk<'a, K, F, V> {
    /// Bind an iterative preorder walker to `tree` and `visitor`.
    ///
    /// Prefer [`Self::from_validated`] when a [`ValidatedFlatTree`] proof is already available;
    /// [`Self::run`] always checks root and visited subtree invariants strictly and never clamps
    /// or silently recovers from invalid metadata.
    #[must_use = "returns the bound iterative preorder walker"]
    #[inline]
    pub const fn new(tree: FlatTree<'a, K, F>, visitor: &'a mut V) -> Self {
        Self { tree, visitor }
    }

    /// Bind an iterative preorder walker to a [`ValidatedFlatTree`] and `visitor`.
    #[must_use = "returns the bound iterative preorder walker"]
    #[inline]
    pub const fn from_validated(tree: ValidatedFlatTree<'a, K, F>, visitor: &'a mut V) -> Self {
        Self {
            tree: tree.into_flat_tree(),
            visitor,
        }
    }

    /// Execute a strictly iterative O(1)-call-stack preorder walk.
    ///
    /// `visitor.leave(index)` is invoked in strict post-order if and only if `enter` (for
    /// [`WalkInterest::Visit`]) or `enter_ancestor` (for [`WalkInterest::AncestorsOnly`]) returned
    /// `Ok(WalkControl::Descend)` and traversal finishes that node's subtree without aborting.
    /// Returning `Ok(WalkControl::SkipSubtree)` skips descendants in O(1) without calling `leave`.
    /// Returning `Err(_)` from any callback or encountering invalid tree metadata aborts traversal
    /// immediately without calling `leave` for any still-open ancestor frames.
    ///
    /// # Errors
    /// Returns [`FlatWalkError::InvalidTree`] on any structural violation (empty tree, root mismatch,
    /// out-of-bounds/invalid `subtree_end`, or child escaping parent subtree) and
    /// [`FlatWalkError::Visitor`] on the first error returned by the bound visitor.
    pub fn run(self) -> Result<(), FlatWalkError<V::Error>>
    where
        K: Copy,
        F: Copy,
        V: FlatVisitorServicePort<K, F>,
    {
        let nodes = self.tree.as_slice();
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
                WalkInterest::SkipSubtree => step.subtree_end,
                WalkInterest::DescendOnly => match leaf {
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
                WalkInterest::AncestorsOnly => match leaf {
                    LeafClass::Leaf => step.subtree_end,
                    LeafClass::Branch => match self
                        .visitor
                        .enter_ancestor(step.index, kind)
                        .map_err(FlatWalkError::Visitor)?
                    {
                        WalkControl::Descend => {
                            pending.push(PendingLeave {
                                end: step.subtree_end,
                                end_index: raw_end,
                                index: step.index,
                                dispatch: LeaveDispatch::Notify,
                            });
                            step.next_after_self
                        }
                        WalkControl::SkipSubtree => step.subtree_end,
                    },
                },
                WalkInterest::Visit => match leaf {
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
                        WalkControl::Descend => {
                            pending.push(PendingLeave {
                                end: step.subtree_end,
                                end_index: raw_end,
                                index: step.index,
                                dispatch: LeaveDispatch::Notify,
                            });
                            step.next_after_self
                        }
                        WalkControl::SkipSubtree => step.subtree_end,
                    },
                },
            };
            cursor = next_cursor;
        }
        Ok(())
    }
}
