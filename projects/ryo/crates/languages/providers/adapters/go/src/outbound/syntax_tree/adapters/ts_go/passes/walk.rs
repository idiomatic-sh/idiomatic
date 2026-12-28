//! Ultra-fast linear-array preorder walk over 16-byte `FlatNode<GoNodeKind, GoField>` slices.

use super::super::adapter::TsGoTreeService;
use super::super::schemas;
use super::super::types::GoNode;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort as _,
};
use ryo_language::walk::concepts::syntax_tree::service::walk_flat_preorder;
use ryo_language::{Flag, Instruments};
use ryo_parser_go::GoNodeKind;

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
        walk_flat_preorder(
            nodes.len(),
            |idx| {
                nodes.get(idx).map_or_else(
                    || schemas::flat_kind_bits(GoNodeKind::SourceFile),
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
            |idx| Ok(GoNode(schemas::try_node_index(idx)?)),
            |idx, node| {
                nodes.get(idx).map_or_else(
                    || self.tree.node(node),
                    |&flat| self.tree.facts_of(idx, flat),
                )
            },
            self.visitor,
        )
    }
}
