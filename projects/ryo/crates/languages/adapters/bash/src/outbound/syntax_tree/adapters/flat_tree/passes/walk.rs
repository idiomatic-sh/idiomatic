//! Linear-array preorder traversal over flat Bash AST nodes honoring `NodeInterest` and `enter_ancestor`.

use super::super::adapter::FlatTreeReader;
use super::super::schemas;
use super::super::types::BashNode;
use crate::domain::nodes::types::Node;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort,
};
use ryo_language::walk::concepts::syntax_tree::service::walk_flat_preorder;
use ryo_language::{ByteSpan, Flag, Instruments};

/// Bound linear-array preorder traversal session pairing `FlatTreeReader` with one engine visitor.
pub(crate) struct FlatPreorderWalkService<'a, T, V> {
    /// Borrowed Bash syntax-tree view.
    tree: &'a T,
    /// Engine-owned preorder callback.
    visitor: &'a mut V,
}

impl<'a, T, V> From<(&'a T, &'a mut V)> for FlatPreorderWalkService<'a, T, V> {
    fn from((tree, visitor): (&'a T, &'a mut V)) -> Self {
        Self { tree, visitor }
    }
}

impl<I, F, S, V> PreorderWalkServicePort
    for FlatPreorderWalkService<'_, FlatTreeReader<'_, I, F, S>, V>
where
    I: Instruments,
    F: Fn(I, ByteSpan) -> S,
    S: LexicalScopeServicePort,
    V: PreorderVisitorServicePort<BashNode>,
{
    fn run(self) -> Result<(), WalkError> {
        let nodes = self.tree.nodes();
        walk_flat_preorder(
            nodes.len(),
            |idx| {
                nodes.get(idx).map_or_else(
                    || schemas::node_kind_bits(Node::Program),
                    |flat| schemas::node_kind_bits(flat.kind),
                )
            },
            |idx| {
                nodes
                    .get(idx)
                    .map_or(Flag::Raised, |flat| schemas::is_leaf(flat.kind))
            },
            |idx| {
                nodes.get(idx).map_or(idx.saturating_add(1_usize), |flat| {
                    schemas::u32_to_usize(flat.subtree_end)
                })
            },
            |idx| Ok(BashNode(schemas::checked_u32(idx)?)),
            |_, node| self.tree.facts_of(schemas::require_node(nodes, node)),
            self.visitor,
        )
    }
}
