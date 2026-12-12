//! Materialization context shared across syntax alternatives.
use crate::prepare::concepts::prefix::types::UnionBranch;
use crate::prepare::types::PlanNodeId;
use crate::prepare::types::PreparedProgram;
use crate::run::types::NativeExtent;
use ryo_table::CellWord;
/// Bundled context for materializing one [`MatcherPlan::Union`] node.
pub(crate) struct UnionMaterialize<'a> {
    /// Compiled program containing prefix matchers and node shapes.
    pub program: &'a PreparedProgram,
    /// Target union plan node ID.
    pub node: PlanNodeId,
    /// Union branch descriptors in deterministic order.
    pub branches: &'a [UnionBranch],
    /// Agreed native tree extent across all branches.
    pub extent: NativeExtent,
    /// Active file identity word.
    pub file: CellWord,
}
