//! Ultra-fast linear-array preorder walk over 20-byte `FlatGoNode` slices.

use super::super::adapter::TsGoTreeService;
use super::super::constants::WALK_STACK_INIT_CAP;
use super::super::schemas;
use super::super::types::GoNode;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{NodeInterest, WalkDecision};
use ryo_language::{Flag, Instruments};

/// Active ancestor awaiting a balanced `visitor.leave` callback when preorder index reaches `end`.
#[derive(Clone, Copy)]
struct PendingLeave {
    /// Exclusive preorder subtree end index at which this ancestor finishes.
    end: usize,
    /// Node handle passed to `visitor.leave`.
    node: GoNode,
}

/// Bound linear-array preorder traversal session over `TsGoTreeService`.
pub(crate) struct TsGoPreorderWalkService<'a, T, V> {
    /// Borrowed flat Go syntax tree view.
    tree: &'a T,
    /// Engine-owned preorder callback.
    visitor: &'a mut V,
}

impl<'a, T, V> From<(&'a T, &'a mut V)> for TsGoPreorderWalkService<'a, T, V> {
    fn from((tree, visitor): (&'a T, &'a mut V)) -> Self {
        Self { tree, visitor }
    }
}

impl<I, V> PreorderWalkServicePort for TsGoPreorderWalkService<'_, TsGoTreeService<'_, I>, V>
where
    I: Instruments,
    V: PreorderVisitorServicePort<GoNode>,
{
    fn run(self) -> Result<(), WalkError> {
        let nodes = self.tree.nodes();
        let mut leaves: Vec<PendingLeave> = Vec::with_capacity(WALK_STACK_INIT_CAP);
        let mut idx = 0_usize;
        while idx < nodes.len() || !leaves.is_empty() {
            if let Some(&top) = leaves.last()
                && top.end <= idx
            {
                if let Some(done) = leaves.pop() {
                    self.visitor.leave(done.node);
                }
                continue;
            }
            let Some(&flat) = nodes.get(idx) else {
                break;
            };
            let node = GoNode(schemas::usize_to_u32(idx));
            let kind = schemas::flat_kind_bits(flat.kind_raw);
            let leaf = schemas::flat_is_leaf(flat.kind_raw);
            let subtree_end = schemas::u32_to_usize(flat.subtree_end);
            let next_idx = match self.visitor.interest(kind) {
                NodeInterest::SkipSubtree => subtree_end,
                NodeInterest::DescendOnly => {
                    if leaf == Flag::Lowered {
                        idx.saturating_add(1_usize)
                    } else {
                        subtree_end
                    }
                }
                NodeInterest::AncestorsOnly if leaf == Flag::Raised => subtree_end,
                NodeInterest::Visit if leaf == Flag::Raised => {
                    self.visitor.visit_leaf(node, self.tree.facts_of(flat))?;
                    subtree_end
                }
                NodeInterest::AncestorsOnly => {
                    if self.visitor.enter_ancestor(node, kind)? == WalkDecision::Descend {
                        leaves.push(PendingLeave {
                            end: subtree_end,
                            node,
                        });
                        idx.saturating_add(1_usize)
                    } else {
                        subtree_end
                    }
                }
                NodeInterest::Visit => {
                    let facts = self.tree.facts_of(flat);
                    if self.visitor.enter(node, facts)? == WalkDecision::Descend {
                        leaves.push(PendingLeave {
                            end: subtree_end,
                            node,
                        });
                        idx.saturating_add(1_usize)
                    } else {
                        subtree_end
                    }
                }
            };
            idx = next_idx;
        }
        Ok(())
    }
}
