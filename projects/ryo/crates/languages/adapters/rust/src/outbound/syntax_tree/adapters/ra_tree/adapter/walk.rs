//! Preorder traversal session over `SyntaxTreeRaTreeService`.

use super::super::passes::traversal::{self, WalkFrameMeta};
use super::super::schemas::{self, GreenChild};
use super::super::types::{FrameLeave, RaNode};
use super::SyntaxTreeRaTreeService;
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::syntax::types as syntax_types;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort as _,
};
use ryo_language::walk::concepts::syntax_tree::schema::{NodeInterest, WalkDecision};
use ryo_language::{ByteSpan, Count, Flag, Instruments};

/// Bound preorder traversal session pairing a `SyntaxTreeRaTreeService` with one engine visitor.
pub(crate) struct RaPreorderWalkService<'a, T, V> {
    /// Borrowed rust-analyzer syntax tree view.
    tree: &'a T,
    /// Engine-owned preorder callback.
    visitor: &'a mut V,
}

impl<'a, T, V> From<(&'a T, &'a mut V)> for RaPreorderWalkService<'a, T, V> {
    fn from((tree, visitor): (&'a T, &'a mut V)) -> Self {
        Self { tree, visitor }
    }
}

impl<'ast, I, F, B, S, V> PreorderWalkServicePort
    for RaPreorderWalkService<'_, SyntaxTreeRaTreeService<'ast, I, F, B, S>, V>
where
    I: Instruments,
    F: FieldsServicePort,
    B: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
    V: PreorderVisitorServicePort<RaNode<'ast>>,
{
    fn run(self) -> Result<(), WalkError> {
        let root = self.tree.root();
        let raw_root = schemas::raw_kind(root.green.0.kind().0);
        let root_kind = schemas::kind_of(raw_root);
        let root_leave = match self.visitor.interest(syntax_types::kind_bits(root_kind)) {
            NodeInterest::SkipSubtree => return Ok(()),
            NodeInterest::DescendOnly => FrameLeave::None,
            NodeInterest::AncestorsOnly | NodeInterest::Visit => {
                if self.visitor.enter(root, self.tree.node(root))? != WalkDecision::Descend {
                    return Ok(());
                }
                FrameLeave::Leave(root)
            }
        };
        let mut stack = Vec::with_capacity(32);
        let root_kids = schemas::green_children(root.green);
        let root_meta = WalkFrameMeta::enter(
            root.green,
            raw_root,
            root_kind,
            traversal::child_cursor(root, self.tree.bom),
            Count::from(root_kids.len()),
            root_leave,
        );
        stack.push((root_kids, root_meta));
        while let Some((iter, meta)) = stack.last_mut() {
            let Some(child) = iter.next() else {
                if let Some((_, popped)) = stack.pop()
                    && let FrameLeave::Leave(node) = popped.into_leave()
                {
                    self.visitor.leave(node);
                }
                continue;
            };
            let child_len = child.len();
            let position = meta.advance_child(child_len);
            let GreenChild::Node { green, .. } = child else {
                continue;
            };
            let input = meta.next_child_input(green, position, child_len);
            let leaf = schemas::is_leaf_kind(input.raw_child);
            let interest = self.visitor.interest(input.kind_bits);
            if interest == NodeInterest::SkipSubtree
                || (leaf == Flag::Raised
                    && matches!(
                        interest,
                        NodeInterest::DescendOnly | NodeInterest::AncestorsOnly
                    ))
            {
                continue;
            }
            let next_leave = if interest == NodeInterest::DescendOnly {
                FrameLeave::None
            } else {
                let visit = self.tree.build_child_visit(input);
                if leaf == Flag::Raised {
                    self.visitor.visit_leaf(visit.node, visit.facts)?;
                    continue;
                } else if self.visitor.enter(visit.node, visit.facts)? == WalkDecision::Descend {
                    FrameLeave::Leave(visit.node)
                } else {
                    continue;
                }
            };
            let kids = schemas::green_children(green);
            let next_meta = WalkFrameMeta::enter(
                input.green,
                input.raw_child,
                input.child_kind,
                position.cursor(),
                Count::from(kids.len()),
                next_leave,
            );
            stack.push((kids, next_meta));
        }
        Ok(())
    }
}
