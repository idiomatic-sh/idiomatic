//! Intern complete signatures against reachable subtree members.
use crate::operator_catalog::errors::OperatorFault;
use rustc_hash::FxHashMap;
use ryo_relations::cells::types::NodeId;
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table::types::CellWord;

/// Projections from the paired session, in the declared order for this operator.
pub(crate) struct SignatureFields<'a, C> {
    /// Token columns on a matching leaf.
    pub(crate) leaf: &'a [C],
    /// Label columns on a matching non-leaf.
    pub(crate) node: &'a [C],
    /// Edge fields ordered before each child class.
    pub(crate) steps: &'a [C],
}

/// Classify reachable members using the child endpoint cursor of the edge relation.
pub(crate) trait SubtreeSignaturesServicePort: ColumnReadServicePort {
    /// Original row positions for one reachable node.
    type Member;
    /// Interned representatives borrowing members from the current traversal.
    type Representatives<'a>
    where
        Self::Member: 'a;
    /// Read a signature lazily. An unresolved child leaves a missing word.
    fn signature<'a>(
        &'a self,
        fields: &'a SignatureFields<'_, Self>,
        member: &'a Self::Member,
        classes: &'a FxHashMap<NodeId, Option<CellWord>>,
    ) -> Option<impl Iterator<Item = Option<CellWord>> + Clone + 'a>;
    /// Reuse the class of the first complete, equal signature.
    fn intern<'a>(
        &self,
        fields: &SignatureFields<'_, Self>,
        member: &'a Self::Member,
        classes: &FxHashMap<NodeId, Option<CellWord>>,
        index: &mut Self::Representatives<'a>,
    ) -> Result<Option<CellWord>, OperatorFault>;
    /// Classify in postorder, retaining missing classes for cycles and incomplete subtrees.
    fn classify(
        &self,
        fields: &SignatureFields<'_, Self>,
        order: &[NodeId],
        members: &FxHashMap<NodeId, Self::Member>,
    ) -> Result<FxHashMap<NodeId, Option<CellWord>>, OperatorFault>;
}
