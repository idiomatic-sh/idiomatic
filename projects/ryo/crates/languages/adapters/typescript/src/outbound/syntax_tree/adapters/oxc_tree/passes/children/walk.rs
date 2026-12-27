//! Explicit iterative preorder traversal over live Oxc AST nodes.

use super::super::super::types::{
    ChildCollector, FieldFilter, InterestFilter, InterestTable, OxcNode,
};
use super::super::{child_emit, facts};
use super::visit_children_collector;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use child_emit::NodeSink;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::PreorderVisitorServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeInterest, SiblingEdges, WalkDecision};
use ryo_language::{Flag, Offset};

/// Initial explicit traversal stack capacity for iterative preorder walking.
const WALK_STACK_INIT_CAP: usize = 64_usize;

/// Explicit enter/leave frame for iterative preorder traversal with zero AST-depth recursion.
enum WalkFrame<'ast> {
    /// Enter or visit `OxcNode`.
    Enter(OxcNode<'ast>),
    /// Post-order notification closing an entered non-leaf `OxcNode`.
    Leave(OxcNode<'ast>),
}

/// Child sink pushing filtered direct children onto the explicit traversal stack.
struct StackSink<'a, 'ast>(&'a mut Vec<WalkFrame<'ast>>);

impl<'ast> NodeSink<'ast> for StackSink<'_, 'ast> {
    #[inline]
    fn accept(&mut self, node: OxcNode<'ast>) {
        self.0.push(WalkFrame::Enter(node));
    }
}

/// Push filtered direct children of `node` onto `stack` in reverse LIFO order.
#[inline]
fn push_node_children<'ast>(
    node: OxcNode<'ast>,
    len: Offset,
    table: &InterestTable,
    stack: &mut Vec<WalkFrame<'ast>>,
) {
    let base = stack.len();
    let mut sink = StackSink(stack);
    let mut sub = ChildCollector {
        out: &mut sink,
        interest: InterestFilter::Table(table),
        wanted: FieldFilter::All,
        parent_ctx: child_emit::parent_context_of(node),
        sib_edges: SiblingEdges::Both,
    };
    visit_children_collector(node, len, &mut sub);
    if let Some(pushed) = stack.get_mut(base..) {
        pushed.reverse();
    }
}

/// Explicit iterative preorder traversal over a live Oxc AST.
pub(in super::super::super) fn walk_preorder<'ast, V>(
    root: OxcNode<'ast>,
    len: Offset,
    table: &InterestTable,
    visitor: &mut V,
) -> Result<(), WalkError>
where
    V: PreorderVisitorServicePort<OxcNode<'ast>>,
{
    let mut stack = Vec::with_capacity(WALK_STACK_INIT_CAP);
    stack.push(WalkFrame::Enter(root));
    while let Some(frame) = stack.pop() {
        match frame {
            WalkFrame::Leave(node) => visitor.leave(node),
            WalkFrame::Enter(node) => {
                let bits = syntax_types::kind_bits(Kind::Node(node.node));
                let interest = table
                    .0
                    .get(usize::from(u16::from(bits)))
                    .copied()
                    .unwrap_or(NodeInterest::Visit);
                match interest {
                    NodeInterest::DescendOnly => {
                        if node.leaf == Flag::Lowered {
                            push_node_children(node, len, table, &mut stack);
                        }
                    }
                    NodeInterest::AncestorsOnly if node.leaf == Flag::Lowered => {
                        if visitor.enter_ancestor(node, bits)? == WalkDecision::Descend {
                            stack.push(WalkFrame::Leave(node));
                            push_node_children(node, len, table, &mut stack);
                        }
                    }
                    NodeInterest::SkipSubtree | NodeInterest::AncestorsOnly => {}
                    NodeInterest::Visit if node.leaf == Flag::Raised => {
                        visitor.visit_leaf(node, facts::node_facts_of(node))?;
                    }
                    NodeInterest::Visit => {
                        if visitor.enter(node, facts::node_facts_of(node))? == WalkDecision::Descend
                        {
                            stack.push(WalkFrame::Leave(node));
                            push_node_children(node, len, table, &mut stack);
                        }
                    }
                }
            }
        }
    }
    Ok(())
}
