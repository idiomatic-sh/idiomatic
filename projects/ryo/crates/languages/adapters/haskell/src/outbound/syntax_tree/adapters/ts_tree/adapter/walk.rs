//! Preorder traversal session over `TsTreeReader` for Haskell.

use super::super::types::HsNode;
use super::TsTreeReader;
use crate::domain::node::interface::NodeServicePort;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort as _,
};
use ryo_language::walk::concepts::syntax_tree::schema::{NodeInterest, WalkDecision};
use ryo_language::{ByteSpan, Flag, Instruments};

/// Preorder traversal frame for `TsPreorderWalkService`.
enum TsWalkFrame<'ast> {
    /// Enter or visit `HsNode`.
    Enter(HsNode<'ast>),
    /// Leave `HsNode` after all descendants finish.
    Leave(HsNode<'ast>),
}

/// Bound preorder traversal session pairing a `TsTreeReader` with one engine visitor.
pub(crate) struct TsPreorderWalkService<'a, T, V> {
    /// Borrowed Haskell syntax-tree view.
    tree: &'a T,
    /// Engine-owned preorder callback.
    visitor: &'a mut V,
}

impl<'a, T, V> From<(&'a T, &'a mut V)> for TsPreorderWalkService<'a, T, V> {
    fn from((tree, visitor): (&'a T, &'a mut V)) -> Self {
        Self { tree, visitor }
    }
}

impl<'ast, I, G, F, S, V> PreorderWalkServicePort
    for TsPreorderWalkService<'_, TsTreeReader<'ast, I, G, F, S>, V>
where
    I: Instruments,
    G: NodeServicePort,
    F: Fn(I, ByteSpan) -> S,
    S: LexicalScopeServicePort,
    V: PreorderVisitorServicePort<HsNode<'ast>>,
{
    fn run(self) -> Result<(), WalkError> {
        let mut stack = Vec::with_capacity(64_usize);
        let mut kids = Vec::with_capacity(16_usize);
        stack.push(TsWalkFrame::Enter(self.tree.root()));
        while let Some(frame) = stack.pop() {
            match frame {
                TsWalkFrame::Leave(node) => self.visitor.leave(node),
                TsWalkFrame::Enter(node) => {
                    let node_facts = self.tree.node(node);
                    let leaf = self.tree.is_leaf(node);
                    let descend = match self.visitor.interest(node_facts.kind) {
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
                            self.visitor.visit_leaf(node, node_facts)?;
                            Flag::Lowered
                        }
                        NodeInterest::AncestorsOnly | NodeInterest::Visit => {
                            if self.visitor.enter(node, node_facts)? == WalkDecision::Descend {
                                stack.push(TsWalkFrame::Leave(node));
                                Flag::Raised
                            } else {
                                Flag::Lowered
                            }
                        }
                    };
                    if descend == Flag::Raised {
                        kids.clear();
                        self.tree.children(node, &mut kids);
                        stack.extend(kids.iter().rev().copied().map(TsWalkFrame::Enter));
                    }
                }
            }
        }
        Ok(())
    }
}
