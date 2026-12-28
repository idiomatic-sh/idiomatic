//! Iterative preorder traversal for the CSS syntax-tree adapter.

use super::{ArenaSlot, CssNode, CssPreorderWalkService, CssTreeService, record_facts};
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::outbound::syntax_tree::adapters::cssparser_tree::constants::WALK_STACK_INIT_CAP;
use crate::outbound::syntax_tree::adapters::cssparser_tree::types::{
    FrameLeave, NodeLink, WalkFrame,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort as _,
};
use ryo_language::walk::concepts::syntax_tree::schema::{NodeInterest, WalkDecision};
use ryo_language::{Flag, Instruments};

impl<I, V> PreorderWalkServicePort for CssPreorderWalkService<'_, CssTreeService<'_, I>, V>
where
    I: Instruments,
    V: PreorderVisitorServicePort<CssNode>,
{
    fn run(self) -> Result<(), WalkError> {
        let root = self.tree.root();
        let ArenaSlot::Found(root_rec) = self.tree.record(root) else {
            return Ok(());
        };
        let root_bits = syntax_types::kind_bits(Kind::Node(root_rec.kind));
        let mut structural_only_depth = 0_usize;
        let root_leave = match self.visitor.interest(root_bits) {
            NodeInterest::SkipSubtree => return Ok(()),
            NodeInterest::DescendOnly => FrameLeave::None,
            NodeInterest::AncestorsOnly | NodeInterest::Visit => {
                match self.visitor.enter(root, record_facts(root_rec))? {
                    WalkDecision::Descend => FrameLeave::Leave(root),
                    WalkDecision::DescendStructuralOnly => {
                        structural_only_depth = structural_only_depth.saturating_add(1_usize);
                        FrameLeave::LeaveStructural(root)
                    }
                    WalkDecision::SkipSubtree => return Ok(()),
                }
            }
        };

        let mut stack = Vec::with_capacity(WALK_STACK_INIT_CAP);
        stack.push(WalkFrame {
            next: root_rec.first_child,
            leave: root_leave,
        });

        while let Some(top) = stack.last_mut() {
            let current = match top.next {
                NodeLink::None => {
                    if let Some(frame) = stack.pop() {
                        match frame.leave {
                            FrameLeave::None => {}
                            FrameLeave::Leave(leaving) => self.visitor.leave(leaving),
                            FrameLeave::LeaveStructural(leaving) => {
                                structural_only_depth =
                                    structural_only_depth.saturating_sub(1_usize);
                                self.visitor.leave(leaving);
                            }
                        }
                    }
                    continue;
                }
                NodeLink::Node(node) => node,
            };
            let ArenaSlot::Found(rec) = self.tree.record(current) else {
                top.next = NodeLink::None;
                continue;
            };
            top.next = rec.next_sibling;

            let bits = syntax_types::kind_bits(Kind::Node(rec.kind));
            let is_leaf = if rec.first_child == NodeLink::None {
                Flag::Raised
            } else {
                Flag::Lowered
            };
            let interest = if structural_only_depth > 0_usize {
                self.visitor.structural_interest(bits)
            } else {
                self.visitor.interest(bits)
            };

            if interest == NodeInterest::SkipSubtree
                || (is_leaf == Flag::Raised
                    && matches!(
                        interest,
                        NodeInterest::DescendOnly | NodeInterest::AncestorsOnly
                    ))
            {
                continue;
            }
            if interest == NodeInterest::DescendOnly {
                stack.push(WalkFrame {
                    next: rec.first_child,
                    leave: FrameLeave::None,
                });
                continue;
            }

            let facts = record_facts(rec);
            if is_leaf == Flag::Raised {
                self.visitor.visit_leaf(current, facts)?;
            } else {
                match self.visitor.enter(current, facts)? {
                    WalkDecision::Descend => {
                        stack.push(WalkFrame {
                            next: rec.first_child,
                            leave: FrameLeave::Leave(current),
                        });
                    }
                    WalkDecision::DescendStructuralOnly => {
                        structural_only_depth = structural_only_depth.saturating_add(1_usize);
                        stack.push(WalkFrame {
                            next: rec.first_child,
                            leave: FrameLeave::LeaveStructural(current),
                        });
                    }
                    WalkDecision::SkipSubtree => {}
                }
            }
        }
        Ok(())
    }
}
