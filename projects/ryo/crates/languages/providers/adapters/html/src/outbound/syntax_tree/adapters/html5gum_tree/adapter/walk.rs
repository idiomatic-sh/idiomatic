//! Iterative preorder traversal service for `HtmlTreeReader`.

use super::{
    CHILD_VEC_INIT_CAP, HtmlNode, HtmlTreeReader, Kind, WALK_STACK_INIT_CAP, facts, schemas,
    syntax_types,
};
use ryo_language::Flag;
use ryo_language::Instruments;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort as _,
};
use ryo_language::walk::concepts::syntax_tree::schema::{NodeInterest, WalkDecision};

/// Preorder traversal frame for `HtmlPreorderWalkService`.
enum HtmlWalkFrame {
    /// Enter or visit `HtmlNode`.
    Enter(HtmlNode),
    /// Leave `HtmlNode` after all descendants finish.
    Leave(HtmlNode),
    /// Restore `DescendStructuralOnly` depth and leave `HtmlNode` after all descendants finish.
    LeaveStructural(HtmlNode),
}

/// Bound preorder traversal session pairing `HtmlTreeReader` with one engine visitor.
pub(crate) struct HtmlPreorderWalkService<'a, T, V> {
    /// Borrowed HTML5 syntax-tree view.
    tree: &'a T,
    /// Engine-owned preorder callback.
    visitor: &'a mut V,
}

impl<'a, T, V> From<(&'a T, &'a mut V)> for HtmlPreorderWalkService<'a, T, V> {
    fn from((tree, visitor): (&'a T, &'a mut V)) -> Self {
        Self { tree, visitor }
    }
}

impl<I, V> PreorderWalkServicePort for HtmlPreorderWalkService<'_, HtmlTreeReader<'_, I>, V>
where
    I: Instruments,
    V: PreorderVisitorServicePort<HtmlNode>,
{
    fn run(self) -> Result<(), WalkError> {
        let mut stack = Vec::with_capacity(WALK_STACK_INIT_CAP);
        let mut kids = Vec::with_capacity(CHILD_VEC_INIT_CAP);
        let mut structural_only_depth = 0_usize;
        stack.push(HtmlWalkFrame::Enter(self.tree.root()));
        while let Some(frame) = stack.pop() {
            match frame {
                HtmlWalkFrame::Leave(node) => self.visitor.leave(node),
                HtmlWalkFrame::LeaveStructural(node) => {
                    structural_only_depth = structural_only_depth.saturating_sub(1_usize);
                    self.visitor.leave(node);
                }
                HtmlWalkFrame::Enter(node) => {
                    let Ok(entry) = facts::resolve_node(self.tree.arena, node) else {
                        continue;
                    };
                    let kind = syntax_types::kind_bits(Kind::Node(schemas::node_kind(entry.kind)));
                    let leaf = schemas::is_leaf(entry.kind);
                    let interest = if structural_only_depth > 0_usize {
                        self.visitor.structural_interest(kind)
                    } else {
                        self.visitor.interest(kind)
                    };
                    let descend = match interest {
                        NodeInterest::SkipSubtree => Flag::Lowered,
                        NodeInterest::DescendOnly => {
                            if leaf == Flag::Lowered {
                                Flag::Raised
                            } else {
                                Flag::Lowered
                            }
                        }
                        NodeInterest::AncestorsOnly if leaf == Flag::Raised => Flag::Lowered,
                        NodeInterest::Visit if leaf == Flag::Raised => {
                            self.visitor.visit_leaf(node, self.tree.node(node))?;
                            Flag::Lowered
                        }
                        NodeInterest::AncestorsOnly | NodeInterest::Visit => {
                            let node_facts = self.tree.node(node);
                            match self.visitor.enter(node, node_facts)? {
                                WalkDecision::Descend => {
                                    stack.push(HtmlWalkFrame::Leave(node));
                                    Flag::Raised
                                }
                                WalkDecision::DescendStructuralOnly => {
                                    structural_only_depth =
                                        structural_only_depth.saturating_add(1_usize);
                                    stack.push(HtmlWalkFrame::LeaveStructural(node));
                                    Flag::Raised
                                }
                                WalkDecision::SkipSubtree => Flag::Lowered,
                            }
                        }
                    };
                    if descend == Flag::Raised {
                        kids.clear();
                        self.tree.children(node, &mut kids);
                        stack.extend(kids.iter().rev().copied().map(HtmlWalkFrame::Enter));
                    }
                }
            }
        }
        Ok(())
    }
}
