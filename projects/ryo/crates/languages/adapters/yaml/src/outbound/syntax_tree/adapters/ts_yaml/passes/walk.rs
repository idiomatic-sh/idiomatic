//! Linear-array preorder traversal over flat YAML AST nodes honoring `NodeInterest` and `enter_ancestor`.

use super::super::adapter::TsYamlTreeService;
use super::super::constants::WALK_STACK_INIT_CAP;
use super::super::schemas;
use super::super::types::YamlNode;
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
    node: YamlNode,
}

/// Bound linear-array preorder traversal session pairing `TsYamlTreeService` with one engine visitor.
pub(crate) struct TsYamlPreorderWalkService<'a, T, V> {
    /// Borrowed YAML syntax-tree view.
    tree: &'a T,
    /// Engine-owned preorder callback.
    visitor: &'a mut V,
}

impl<'a, T, V> From<(&'a T, &'a mut V)> for TsYamlPreorderWalkService<'a, T, V> {
    fn from((tree, visitor): (&'a T, &'a mut V)) -> Self {
        Self { tree, visitor }
    }
}

/// Cohesive iterative preorder walker holding the pending-leave ancestor stack.
struct FlatWalker<'a, V> {
    /// Engine-owned preorder callback.
    visitor: &'a mut V,
    /// Stack of open ancestors awaiting `visitor.leave`.
    leaves: Vec<PendingLeave>,
}

impl<V: PreorderVisitorServicePort<YamlNode>> FlatWalker<'_, V> {
    /// Pop and notify all finished ancestors whose subtree ended at or before `current_idx`.
    #[inline]
    fn flush_leaves(&mut self, current_idx: usize) {
        while let Some(&top) = self.leaves.last() {
            if top.end > current_idx {
                break;
            }
            if let Some(done) = self.leaves.pop() {
                self.visitor.leave(done.node);
            }
        }
    }
}

impl<I, V> PreorderWalkServicePort for TsYamlPreorderWalkService<'_, TsYamlTreeService<'_, I>, V>
where
    I: Instruments,
    V: PreorderVisitorServicePort<YamlNode>,
{
    fn run(self) -> Result<(), WalkError> {
        let nodes = self.tree.nodes();
        let mut walker = FlatWalker {
            visitor: self.visitor,
            leaves: Vec::with_capacity(WALK_STACK_INIT_CAP),
        };
        let mut idx = 0_usize;
        while let Some(&flat) = nodes.get(idx) {
            walker.flush_leaves(idx);
            let node = YamlNode(schemas::usize_to_u32(idx));
            let kind = schemas::flat_kind_bits(flat.kind);
            let leaf = schemas::flat_is_leaf(flat.kind);
            let subtree_end = schemas::u32_to_usize(flat.subtree_end);
            let next_idx = match walker.visitor.interest(kind) {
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
                    walker.visitor.visit_leaf(node, self.tree.facts_of(flat))?;
                    subtree_end
                }
                NodeInterest::AncestorsOnly => {
                    if walker.visitor.enter_ancestor(node, kind)? == WalkDecision::Descend {
                        walker.leaves.push(PendingLeave {
                            end: subtree_end,
                            node,
                        });
                        idx.saturating_add(1_usize)
                    } else {
                        subtree_end
                    }
                }
                NodeInterest::Visit => {
                    let node_facts = self.tree.facts_of(flat);
                    if walker.visitor.enter(node, node_facts)? == WalkDecision::Descend {
                        walker.leaves.push(PendingLeave {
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
        walker.flush_leaves(nodes.len());
        Ok(())
    }
}
