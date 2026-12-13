//! Materialization context shared across syntax alternatives.
use crate::prepare::concepts::prefix::types::UnionBranch;
use crate::prepare::types::PlanNodeId;
use crate::prepare::types::PreparedProgram;
use crate::run::types::NativeExtent;
use ryo_table::CellWord;
/// Bundled context for materializing one
/// [`MatcherPlan::Union`](crate::prepare::concepts::prefix::types::MatcherPlan::Union) node.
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

use crate::prepare::concepts::prefix::types::PrefixDedup;
use crate::run::concepts::prefix::types::MatcherFileState;
/// Resolved per-branch states and deduplication requirement for a union node.
pub(crate) struct ResolvedUnion {
    /// Resolved state for each branch in `branches` order.
    pub states: Vec<MatcherFileState>,
    /// Number of non-empty branches.
    pub non_empty_count: ryo_table::Count,
    /// Deduplication requirement of the sole non-empty branch when `non_empty_count == 1`.
    pub single_dedup: PrefixDedup,
}
