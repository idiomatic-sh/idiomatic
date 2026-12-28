//! Preorder traversal session over `SqlTreeService`.

use super::super::constants::WALK_STACK_INIT_CAP;
use super::super::schemas;
use super::super::types::{FrameLeave, NodeLink, RecordLookup, SqlNode, SqlNodeRecord, WalkFrame};
use super::SqlTreeService;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort as _,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    NodeFacts, NodeInterest, NodeOperator, OperatorTag, WalkDecision,
};
use ryo_language::{ByteSpan, Flag, Instruments};

/// Build `NodeFacts` directly from one `SqlNodeRecord`.
#[inline]
pub(super) fn record_facts(rec: &SqlNodeRecord) -> NodeFacts {
    let tag = match rec.operator {
        NodeOperator::Absent => OperatorTag::Absent,
        NodeOperator::Present { kind, .. } => OperatorTag::Kind(kind),
    };
    NodeFacts {
        kind: syntax_types::kind_bits(Kind::Node(rec.kind)),
        field: rec.field,
        tag,
        span: rec.span,
    }
}

/// Bound preorder traversal session pairing `SqlTreeService` with one engine visitor.
pub(crate) struct SqlPreorderWalkService<'a, T, V> {
    /// Borrowed SQL syntax-tree view.
    tree: &'a T,
    /// Engine-owned preorder callback.
    visitor: &'a mut V,
}

impl<'a, T, V> From<(&'a T, &'a mut V)> for SqlPreorderWalkService<'a, T, V> {
    fn from((tree, visitor): (&'a T, &'a mut V)) -> Self {
        Self { tree, visitor }
    }
}

/// Apply an `enter` / `enter_ancestor` `WalkDecision`, pushing a leave frame when descending.
#[inline]
fn apply_sql_decision<V>(
    decision: WalkDecision,
    node: SqlNode,
    first_child: NodeLink,
    next_sibling: NodeLink,
    stack: &mut Vec<WalkFrame>,
    structural_only_depth: &mut usize,
    visitor: &mut V,
) -> NodeLink
where
    V: PreorderVisitorServicePort<SqlNode>,
{
    let leave = match decision {
        WalkDecision::SkipSubtree => return next_sibling,
        WalkDecision::Descend => {
            if first_child == NodeLink::None {
                visitor.leave(node);
                return next_sibling;
            }
            FrameLeave::Leave(node)
        }
        WalkDecision::DescendStructuralOnly => {
            if first_child == NodeLink::None {
                visitor.leave(node);
                return next_sibling;
            }
            *structural_only_depth = structural_only_depth.saturating_add(1_usize);
            FrameLeave::LeaveStructural(node)
        }
    };
    stack.push(WalkFrame {
        next: next_sibling,
        leave,
    });
    first_child
}

impl<I, F, S, V> PreorderWalkServicePort
    for SqlPreorderWalkService<'_, SqlTreeService<'_, I, F, S>, V>
where
    I: Instruments,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
    V: PreorderVisitorServicePort<SqlNode>,
{
    fn run(self) -> Result<(), WalkError> {
        if self.tree.nodes.is_empty() {
            return Ok(());
        }
        let mut stack: Vec<WalkFrame> = Vec::with_capacity(WALK_STACK_INIT_CAP);
        let mut structural_only_depth = 0_usize;
        let mut current = NodeLink::Node(self.tree.root());
        loop {
            match current {
                NodeLink::Node(node) => {
                    let RecordLookup::Found(rec) = self.tree.record(node) else {
                        current = NodeLink::None;
                        continue;
                    };
                    let kind = syntax_types::kind_bits(Kind::Node(rec.kind));
                    let leaf = schemas::node_is_leaf(rec.kind);
                    let next_sibling = rec.next_sibling;
                    let first_child = rec.first_child;
                    let interest = if structural_only_depth > 0_usize {
                        self.visitor.structural_interest(kind)
                    } else {
                        self.visitor.interest(kind)
                    };
                    current = match interest {
                        NodeInterest::SkipSubtree => next_sibling,
                        NodeInterest::DescendOnly => {
                            if leaf == Flag::Lowered && first_child != NodeLink::None {
                                stack.push(WalkFrame {
                                    next: next_sibling,
                                    leave: FrameLeave::None,
                                });
                                first_child
                            } else {
                                next_sibling
                            }
                        }
                        NodeInterest::AncestorsOnly if leaf == Flag::Raised => next_sibling,
                        NodeInterest::Visit if leaf == Flag::Raised => {
                            self.visitor.visit_leaf(node, record_facts(rec))?;
                            next_sibling
                        }
                        NodeInterest::AncestorsOnly => {
                            let decision = self.visitor.enter_ancestor(node, kind)?;
                            apply_sql_decision(
                                decision,
                                node,
                                first_child,
                                next_sibling,
                                &mut stack,
                                &mut structural_only_depth,
                                self.visitor,
                            )
                        }
                        NodeInterest::Visit => {
                            let decision = self.visitor.enter(node, record_facts(rec))?;
                            apply_sql_decision(
                                decision,
                                node,
                                first_child,
                                next_sibling,
                                &mut stack,
                                &mut structural_only_depth,
                                self.visitor,
                            )
                        }
                    };
                }
                NodeLink::None => {
                    let Some(frame) = stack.pop() else {
                        break;
                    };
                    match frame.leave {
                        FrameLeave::None => {}
                        FrameLeave::Leave(done) => self.visitor.leave(done),
                        FrameLeave::LeaveStructural(done) => {
                            structural_only_depth = structural_only_depth.saturating_sub(1_usize);
                            self.visitor.leave(done);
                        }
                    }
                    current = frame.next;
                }
            }
        }
        Ok(())
    }
}
