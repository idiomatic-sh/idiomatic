//! Preorder traversal session pairing an `OxcTreeReader` with one engine visitor.

use super::super::adapter::OxcTreeReader;
use super::super::types::{InterestTable, OxcNode};
use super::children;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use ryo_language::Instruments;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort as _,
};
use ryo_language::walk::concepts::syntax_tree::schema::NodeInterest;
use strum::{EnumCount as _, IntoEnumIterator as _};

/// Bound preorder traversal session pairing an `OxcTreeReader` with one engine visitor.
pub(crate) struct OxcPreorderWalkService<'a, T, V> {
    /// Borrowed Oxc syntax tree view.
    tree: &'a T,
    /// Engine-owned preorder callback.
    visitor: &'a mut V,
}

impl<'a, T, V> From<(&'a T, &'a mut V)> for OxcPreorderWalkService<'a, T, V> {
    fn from((tree, visitor): (&'a T, &'a mut V)) -> Self {
        Self { tree, visitor }
    }
}

impl<'ast, I, D, V> PreorderWalkServicePort
    for OxcPreorderWalkService<'_, OxcTreeReader<'ast, I, D>, V>
where
    I: Instruments,
    D: DecodedServicePort,
    V: PreorderVisitorServicePort<OxcNode<'ast>>,
{
    fn run(self) -> Result<(), WalkError> {
        let mut active_interests = [NodeInterest::Visit; Node::COUNT];
        let mut structural_interests = [NodeInterest::Visit; Node::COUNT];
        for node_kind in Node::iter() {
            let bits = syntax_types::kind_bits(Kind::Node(node_kind));
            let idx = usize::from(u16::from(bits));
            if let Some(slot) = active_interests.get_mut(idx) {
                *slot = self.visitor.interest(bits);
            }
            if let Some(slot) = structural_interests.get_mut(idx) {
                *slot = self.visitor.structural_interest(bits);
            }
        }
        let active_table = InterestTable(active_interests);
        let structural_table = InterestTable(structural_interests);
        children::walk_preorder(
            self.tree.root(),
            self.tree.source_len(),
            &active_table,
            &structural_table,
            self.visitor,
        )
    }
}
