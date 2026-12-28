//! Preorder traversal session over `SyntaxTreeRaTreeService`.

use super::super::passes::traversal::{self, WalkFrameMeta};
use super::super::schemas::{self, GreenChild};
use super::super::types::{FrameLeave, NodePosition, RaNode};
use super::SyntaxTreeRaTreeService;
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::syntax::types as syntax_types;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort as _,
};
use ryo_language::walk::concepts::syntax_tree::schema::{NodeInterest, WalkDecision};
use ryo_language::{ByteSpan, Count, FieldCode, Flag, Instruments};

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

/// Closed action returned after invoking `enter` / `enter_ancestor` on one node.
enum EnterAction<'ast> {
    /// Descend into the node's children and apply `FrameLeave` upon exit.
    Descend(FrameLeave<'ast>),
    /// Skip all descendants of this node.
    Skip,
}

/// Translate a `WalkDecision` into a closed `EnterAction`.
#[inline]
fn decision_leave<'ast>(
    decision: WalkDecision,
    node: RaNode<'ast>,
    structural_only_depth: &mut usize,
) -> EnterAction<'ast> {
    match decision {
        WalkDecision::Descend => EnterAction::Descend(FrameLeave::Leave(node)),
        WalkDecision::DescendStructuralOnly => {
            *structural_only_depth = structural_only_depth.saturating_add(1_usize);
            EnterAction::Descend(FrameLeave::LeaveStructural(node))
        }
        WalkDecision::SkipSubtree => EnterAction::Skip,
    }
}

/// Pop the finished top frame from `stack`, restoring `structural_only_depth` and calling `visitor.leave`.
#[inline]
fn pop_finished_frame<'ast, I, V>(
    stack: &mut Vec<(I, WalkFrameMeta<'ast>)>,
    visitor: &mut V,
    structural_only_depth: &mut usize,
) where
    V: PreorderVisitorServicePort<RaNode<'ast>>,
{
    if let Some((_, popped)) = stack.pop() {
        match popped.into_leave() {
            FrameLeave::None => {}
            FrameLeave::Leave(node) => visitor.leave(node),
            FrameLeave::LeaveStructural(node) => {
                *structural_only_depth = structural_only_depth.saturating_sub(1_usize);
                visitor.leave(node);
            }
        }
    }
}

/// Evaluate interest and enter/skip decision on the file root node.
#[inline]
fn enter_root<'ast, T, V>(
    tree: &T,
    visitor: &mut V,
    root: RaNode<'ast>,
    root_kind_bits: ryo_language::KindBits,
    structural_only_depth: &mut usize,
) -> Result<EnterAction<'ast>, WalkError>
where
    T: ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort<
            Node = RaNode<'ast>,
        >,
    V: PreorderVisitorServicePort<RaNode<'ast>>,
{
    match visitor.interest(root_kind_bits) {
        NodeInterest::SkipSubtree => Ok(EnterAction::Skip),
        NodeInterest::DescendOnly => Ok(EnterAction::Descend(FrameLeave::None)),
        NodeInterest::AncestorsOnly => {
            let decision = visitor.enter_ancestor(root, root_kind_bits)?;
            Ok(decision_leave(decision, root, structural_only_depth))
        }
        NodeInterest::Visit => {
            let decision = visitor.enter(root, tree.node(root))?;
            Ok(decision_leave(decision, root, structural_only_depth))
        }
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
        let root_kind_bits = syntax_types::kind_bits(root_kind);
        let mut structural_only_depth = 0_usize;
        let EnterAction::Descend(root_leave) = enter_root(
            self.tree,
            self.visitor,
            root,
            root_kind_bits,
            &mut structural_only_depth,
        )?
        else {
            return Ok(());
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
                pop_finished_frame(&mut stack, self.visitor, &mut structural_only_depth);
                continue;
            };
            let child_len = child.len();
            let position = meta.advance_child(child_len);
            let GreenChild::Node { green, .. } = child else {
                continue;
            };
            let input = meta.next_child_input(green, position, child_len);
            let leaf = schemas::is_leaf_kind(input.raw_child);
            let interest = if structural_only_depth > 0_usize {
                self.visitor.structural_interest(input.kind_bits)
            } else {
                self.visitor.interest(input.kind_bits)
            };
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
            } else if interest == NodeInterest::AncestorsOnly {
                let node = RaNode {
                    green: input.green,
                    start: input.span.start,
                    field: FieldCode::NO_FIELD,
                    ordinal: input.ordinal,
                    position: NodePosition::Child,
                    sib_edges: input.sib_edges,
                };
                let decision = self.visitor.enter_ancestor(node, input.kind_bits)?;
                let EnterAction::Descend(leave) =
                    decision_leave(decision, node, &mut structural_only_depth)
                else {
                    continue;
                };
                leave
            } else {
                let visit = self.tree.build_child_visit(input);
                if leaf == Flag::Raised {
                    self.visitor.visit_leaf(visit.node, visit.facts)?;
                    continue;
                }
                let decision = self.visitor.enter(visit.node, visit.facts)?;
                let EnterAction::Descend(leave) =
                    decision_leave(decision, visit.node, &mut structural_only_depth)
                else {
                    continue;
                };
                leave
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
