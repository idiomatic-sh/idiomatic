//! Linear-array preorder traversal over flat YAML AST nodes honoring `NodeInterest` and `enter_ancestor`.

use super::super::adapter::TsYamlTreeService;
use super::super::schemas;
use super::super::types::YamlNode;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort as _,
};
use ryo_language::walk::concepts::syntax_tree::service::walk_flat_preorder;
use ryo_language::{Flag, Instruments};
use ryo_parser_yaml::YamlNodeKind;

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

impl<I, V> PreorderWalkServicePort for TsYamlPreorderWalkService<'_, TsYamlTreeService<'_, I>, V>
where
    I: Instruments,
    V: PreorderVisitorServicePort<YamlNode>,
{
    fn run(self) -> Result<(), WalkError> {
        let nodes = self.tree.nodes();
        walk_flat_preorder(
            nodes.len(),
            |idx| {
                nodes.get(idx).map_or_else(
                    || schemas::flat_kind_bits(YamlNodeKind::Stream),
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
            |idx| Ok(YamlNode(schemas::checked_u32(idx)?)),
            |idx, node| {
                nodes.get(idx).map_or_else(
                    || self.tree.node(node),
                    |&flat| TsYamlTreeService::<I>::facts_of(flat),
                )
            },
            self.visitor,
        )
    }
}
