//! Explicit iterative preorder traversal over live Oxc AST nodes.

use super::super::super::types::{
    ChildCollector, FieldFilter, InterestFilter, InterestTable, OxcNode,
};
use super::super::{child_emit, facts};
use crate::domain::syntax::types::{self as syntax_types, Kind};
use child_emit::NodeSink;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::PreorderVisitorServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeInterest, SiblingEdges, WalkDecision};
use ryo_language::{Flag, KindBits, Offset};

/// Initial explicit traversal stack capacity for iterative preorder walking.
const WALK_STACK_INIT_CAP: usize = 64_usize;

/// Closed error propagation state for inline leading-leaf dispatch inside `StackSink`.
enum WalkStatus {
    /// Traversal is healthy and may continue dispatching visitors.
    Ok,
    /// A visitor callback returned `Err`; abort traversal and propagate this error.
    Err(WalkError),
}

/// Pre-classified enter/leave frame for iterative preorder traversal with zero AST-depth recursion.
enum WalkFrame<'ast> {
    /// Terminal leaf node interested in `visit_leaf`.
    VisitLeaf(OxcNode<'ast>),
    /// Non-leaf node interested in `enter` / `leave`.
    EnterBranch(OxcNode<'ast>),
    /// Non-leaf ancestor node interested in `enter_ancestor` / `leave`.
    EnterAncestor {
        /// Borrowed AST node handle.
        node: OxcNode<'ast>,
        /// Precomputed vocabulary kind bits.
        kind: KindBits,
    },
    /// Non-leaf node skipped by visitor callbacks whose descendants must still be visited.
    Descend(OxcNode<'ast>),
    /// Post-order notification closing an entered non-leaf `OxcNode`.
    Leave(OxcNode<'ast>),
    /// Post-order notification closing a `DescendStructuralOnly` non-leaf `OxcNode`.
    LeaveStructural(OxcNode<'ast>),
}

/// Child sink pushing pre-classified direct children onto the explicit stack and inline-dispatching leading leaves.
struct StackSink<'a, 'ast, V> {
    /// Explicit iterative traversal frame stack.
    frames: &'a mut Vec<WalkFrame<'ast>>,
    /// Engine-owned preorder visitor invoked inline for leading leaf children.
    visitor: &'a mut V,
    /// Stack height at the start of the active `push_node_children` expansion.
    children_base: usize,
    /// Sticky visitor error captured during inline leading-leaf dispatch.
    status: WalkStatus,
}

impl<'ast, V> NodeSink<'ast> for StackSink<'_, 'ast, V>
where
    V: PreorderVisitorServicePort<OxcNode<'ast>>,
{
    #[inline]
    fn accept(&mut self, node: OxcNode<'ast>) {
        self.accept_classified(node, NodeInterest::Visit);
    }

    #[inline]
    fn accept_classified(&mut self, node: OxcNode<'ast>, interest: NodeInterest) {
        if matches!(self.status, WalkStatus::Err(_)) {
            return;
        }
        match interest {
            NodeInterest::SkipSubtree => {}
            NodeInterest::DescendOnly => {
                if node.leaf == Flag::Lowered {
                    self.frames.push(WalkFrame::Descend(node));
                }
            }
            NodeInterest::AncestorsOnly => {
                if node.leaf == Flag::Lowered {
                    let kind = syntax_types::kind_bits(Kind::Node(node.node));
                    self.frames.push(WalkFrame::EnterAncestor { node, kind });
                }
            }
            NodeInterest::Visit if node.leaf == Flag::Raised => {
                if self.frames.len() == self.children_base {
                    if let Err(err) = self.visitor.visit_leaf(node, facts::node_facts_of(node)) {
                        self.status = WalkStatus::Err(err);
                    }
                } else {
                    self.frames.push(WalkFrame::VisitLeaf(node));
                }
            }
            NodeInterest::Visit => {
                self.frames.push(WalkFrame::EnterBranch(node));
            }
        }
    }
}

/// Push filtered direct children of `node` onto `frames` in reverse LIFO order, inline-dispatching leading leaves.
#[inline]
fn push_node_children<'ast, V>(
    frames: &mut Vec<WalkFrame<'ast>>,
    visitor: &mut V,
    node: OxcNode<'ast>,
    len: Offset,
    table: &InterestTable,
) -> Result<(), WalkError>
where
    V: PreorderVisitorServicePort<OxcNode<'ast>>,
{
    let base = frames.len();
    let mut sink = StackSink {
        frames,
        visitor,
        children_base: base,
        status: WalkStatus::Ok,
    };
    let mut sub = ChildCollector {
        out: &mut sink,
        interest: InterestFilter::Table(table),
        wanted: FieldFilter::All,
        parent_ctx: child_emit::parent_context_of(node),
        sib_edges: SiblingEdges::Both,
    };
    super::visit_children_collector(&mut sub, node, len);
    if let WalkStatus::Err(err) = sink.status {
        return Err(err);
    }
    if let Some(pushed) = frames.get_mut(base..) {
        pushed.reverse();
    }
    Ok(())
}

/// Explicit iterative preorder traversal over a live Oxc AST.
pub(in super::super::super) fn walk_preorder<'ast, V>(
    root: OxcNode<'ast>,
    len: Offset,
    active_table: &InterestTable,
    structural_table: &InterestTable,
    visitor: &mut V,
) -> Result<(), WalkError>
where
    V: PreorderVisitorServicePort<OxcNode<'ast>>,
{
    let root_bits = syntax_types::kind_bits(Kind::Node(root.node));
    let root_interest = match active_table.0.get(usize::from(u16::from(root_bits))) {
        Some(&entry) => entry,
        None => NodeInterest::Visit,
    };
    if root_interest == NodeInterest::SkipSubtree {
        return Ok(());
    }
    let mut frames = Vec::with_capacity(WALK_STACK_INIT_CAP);
    match root_interest {
        NodeInterest::DescendOnly => frames.push(WalkFrame::Descend(root)),
        NodeInterest::AncestorsOnly => frames.push(WalkFrame::EnterAncestor {
            node: root,
            kind: root_bits,
        }),
        NodeInterest::Visit => frames.push(WalkFrame::EnterBranch(root)),
        NodeInterest::SkipSubtree => {}
    }
    let mut structural_only_depth = 0_usize;
    let mut cur_table = active_table;
    while let Some(frame) = frames.pop() {
        match frame {
            WalkFrame::Leave(node) => visitor.leave(node),
            WalkFrame::LeaveStructural(node) => {
                structural_only_depth = structural_only_depth.saturating_sub(1_usize);
                if structural_only_depth == 0_usize {
                    cur_table = active_table;
                }
                visitor.leave(node);
            }
            WalkFrame::VisitLeaf(node) => visitor.visit_leaf(node, facts::node_facts_of(node))?,
            WalkFrame::Descend(node) => {
                push_node_children(&mut frames, visitor, node, len, cur_table)?;
            }
            WalkFrame::EnterAncestor { node, kind } => match visitor.enter_ancestor(node, kind)? {
                WalkDecision::Descend => {
                    frames.push(WalkFrame::Leave(node));
                    push_node_children(&mut frames, visitor, node, len, cur_table)?;
                }
                WalkDecision::DescendStructuralOnly => {
                    structural_only_depth = structural_only_depth.saturating_add(1_usize);
                    cur_table = structural_table;
                    frames.push(WalkFrame::LeaveStructural(node));
                    push_node_children(&mut frames, visitor, node, len, cur_table)?;
                }
                WalkDecision::SkipSubtree => {}
            },
            WalkFrame::EnterBranch(node) => {
                match visitor.enter(node, facts::node_facts_of(node))? {
                    WalkDecision::Descend => {
                        frames.push(WalkFrame::Leave(node));
                        push_node_children(&mut frames, visitor, node, len, cur_table)?;
                    }
                    WalkDecision::DescendStructuralOnly => {
                        structural_only_depth = structural_only_depth.saturating_add(1_usize);
                        cur_table = structural_table;
                        frames.push(WalkFrame::LeaveStructural(node));
                        push_node_children(&mut frames, visitor, node, len, cur_table)?;
                    }
                    WalkDecision::SkipSubtree => {}
                }
            }
        }
    }
    Ok(())
}
