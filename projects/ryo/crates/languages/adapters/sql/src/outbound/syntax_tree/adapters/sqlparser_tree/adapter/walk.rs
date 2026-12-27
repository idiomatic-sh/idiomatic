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
                    match self.visitor.interest(kind) {
                        NodeInterest::SkipSubtree => {
                            current = next_sibling;
                        }
                        NodeInterest::DescendOnly => {
                            if leaf == Flag::Lowered && first_child != NodeLink::None {
                                stack.push(WalkFrame {
                                    next: next_sibling,
                                    leave: FrameLeave::None,
                                });
                                current = first_child;
                            } else {
                                current = next_sibling;
                            }
                        }
                        NodeInterest::AncestorsOnly if leaf == Flag::Raised => {
                            current = next_sibling;
                        }
                        NodeInterest::Visit if leaf == Flag::Raised => {
                            self.visitor.visit_leaf(node, record_facts(rec))?;
                            current = next_sibling;
                        }
                        NodeInterest::AncestorsOnly => {
                            if self.visitor.enter_ancestor(node, kind)? == WalkDecision::Descend {
                                if first_child == NodeLink::None {
                                    self.visitor.leave(node);
                                    current = next_sibling;
                                } else {
                                    stack.push(WalkFrame {
                                        next: next_sibling,
                                        leave: FrameLeave::Leave(node),
                                    });
                                    current = first_child;
                                }
                            } else {
                                current = next_sibling;
                            }
                        }
                        NodeInterest::Visit => {
                            if self.visitor.enter(node, record_facts(rec))? == WalkDecision::Descend
                            {
                                if first_child == NodeLink::None {
                                    self.visitor.leave(node);
                                    current = next_sibling;
                                } else {
                                    stack.push(WalkFrame {
                                        next: next_sibling,
                                        leave: FrameLeave::Leave(node),
                                    });
                                    current = first_child;
                                }
                            } else {
                                current = next_sibling;
                            }
                        }
                    }
                }
                NodeLink::None => {
                    let Some(frame) = stack.pop() else {
                        break;
                    };
                    if let FrameLeave::Leave(done) = frame.leave {
                        self.visitor.leave(done);
                    }
                    current = frame.next;
                }
            }
        }
        Ok(())
    }
}
