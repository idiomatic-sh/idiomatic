//! Ultra-fast linear-array preorder walk over 16-byte `FlatNode<ElixirNodeKind, ElixirField>` slices.

use super::super::adapter::ExTreeReader;
use super::super::schemas;
use super::super::types::ExNode;
use super::bindings::ScopeBuilderServicePort;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort as _,
};
use ryo_language::walk::concepts::syntax_tree::service::walk_flat_preorder;
use ryo_language::{Flag, Instruments};
use ryo_parser_elixir::ElixirNodeKind;

/// Bound linear-array preorder traversal session over `ExTreeReader`.
pub(crate) struct ExPreorderWalkService<'a, T, V> {
    /// Borrowed flat Elixir syntax-tree view.
    tree: &'a T,
    /// Engine-owned preorder callback.
    visitor: &'a mut V,
}

impl<'a, T, V> From<(&'a T, &'a mut V)> for ExPreorderWalkService<'a, T, V> {
    fn from((tree, visitor): (&'a T, &'a mut V)) -> Self {
        Self { tree, visitor }
    }
}

impl<I, F, V> PreorderWalkServicePort for ExPreorderWalkService<'_, ExTreeReader<'_, '_, I, F>, V>
where
    I: Instruments,
    F: ScopeBuilderServicePort<I>,
    V: PreorderVisitorServicePort<ExNode>,
{
    fn run(self) -> Result<(), WalkError> {
        let nodes = self.tree.nodes();
        walk_flat_preorder(
            nodes.len(),
            |idx| {
                nodes.get(idx).map_or_else(
                    || schemas::flat_kind_bits(ElixirNodeKind::Source),
                    |flat| schemas::flat_kind_bits(flat.kind()),
                )
            },
            |idx| {
                nodes
                    .get(idx)
                    .map_or(Flag::Raised, |flat| schemas::flat_is_leaf(flat.kind()))
            },
            |idx| {
                nodes.get(idx).map_or(idx.saturating_add(1_usize), |flat| {
                    schemas::u32_to_usize(u32::from(flat.subtree_end()))
                })
            },
            |idx| Ok(ExNode(schemas::try_node_index(idx)?)),
            |idx, node| {
                nodes.get(idx).map_or_else(
                    || self.tree.node(node),
                    |&flat| self.tree.facts_of(node, flat),
                )
            },
            self.visitor,
        )
    }
}
