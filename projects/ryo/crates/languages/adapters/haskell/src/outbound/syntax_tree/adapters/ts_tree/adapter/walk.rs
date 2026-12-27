//! Ultra-fast linear-array preorder walk over 16-byte `FlatNode<HaskellNodeKind, HaskellField>` slices.

use super::super::schemas;
use super::super::types::HsNode;
use super::TsTreeReader;
use crate::domain::node::interface::NodeServicePort;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort,
};
use ryo_language::walk::concepts::syntax_tree::service::walk_flat_preorder;
use ryo_language::{ByteSpan, Flag, Instruments};
use ryo_parser_haskell::HaskellNodeKind;

/// Bound linear-array preorder traversal session pairing a `TsTreeReader` with one engine visitor.
pub(crate) struct TsPreorderWalkService<'a, T, V> {
    /// Borrowed flat Haskell syntax-tree view.
    tree: &'a T,
    /// Engine-owned preorder callback.
    visitor: &'a mut V,
}

impl<'a, T, V> From<(&'a T, &'a mut V)> for TsPreorderWalkService<'a, T, V> {
    fn from((tree, visitor): (&'a T, &'a mut V)) -> Self {
        Self { tree, visitor }
    }
}

impl<I, G, F, S, V> PreorderWalkServicePort
    for TsPreorderWalkService<'_, TsTreeReader<'_, I, G, F, S>, V>
where
    I: Instruments,
    G: NodeServicePort,
    F: Fn(I, ByteSpan) -> S,
    S: LexicalScopeServicePort,
    V: PreorderVisitorServicePort<HsNode>,
{
    fn run(self) -> Result<(), WalkError> {
        let nodes = self.tree.flat_nodes();
        walk_flat_preorder(
            nodes.len(),
            |idx| {
                nodes.get(idx).map_or_else(
                    || schemas::flat_kind_bits(HaskellNodeKind::Haskell),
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
            |idx| Ok(HsNode(schemas::try_usize_to_u32(idx)?)),
            |_, node| self.tree.facts_of(node, schemas::require_node(nodes, node)),
            self.visitor,
        )
    }
}
