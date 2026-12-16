//! Intern complete signatures against reachable subtree members.
use crate::operator_catalog::errors::OperatorFault;
use rustc_hash::FxHashMap;
use ryo_relations::cells::types::NodeId;
use ryo_table::table::types::CellWord;

/// Classify reachable members against one fixed set of label and edge projections.
pub(crate) trait SubtreeSignaturesServicePort {
    /// Original row positions for one reachable node.
    type Member;
    /// Interned representatives borrowing members from the current traversal.
    type Representatives<'a>
    where
        Self::Member: 'a;
    /// Read a signature lazily. An unresolved child leaves a missing word.
    fn signature<'a>(
        &'a self,
        member: &'a Self::Member,
        classes: &'a FxHashMap<NodeId, Option<CellWord>>,
    ) -> Option<impl Iterator<Item = Option<CellWord>> + Clone + 'a>;
    /// Reuse the class of the first complete, equal signature.
    fn intern<'a>(
        &self,
        member: &'a Self::Member,
        classes: &FxHashMap<NodeId, Option<CellWord>>,
        index: &mut Self::Representatives<'a>,
    ) -> Result<Option<CellWord>, OperatorFault>;
    /// Classify in postorder, retaining missing classes for cycles and incomplete subtrees.
    fn classify(
        &self,
        order: &[NodeId],
        members: &FxHashMap<NodeId, Self::Member>,
    ) -> Result<FxHashMap<NodeId, Option<CellWord>>, OperatorFault>;
}
