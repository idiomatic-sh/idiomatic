//! Materialization context shared across syntax alternatives.
use crate::prefix::types::{MatcherFileState, PrefixEpoch, PrefixScratch};
use crate::prepare::concepts::prefix::types::{PrefixDedup, PrefixMatcherId, UnionBranch};
use crate::prepare::types::PreparedProgram;
use crate::run::concepts::prefix_materialize::types::{PendingMatcher, WriteSpec};
use crate::run::types::NativeExtent;
use crate::steps::types::PlanNodeId;
use ryo_table::table::types::{CellWord, Count, Position};
use std::borrow::Cow;

/// Unresolved branch with an initial state from the current file and program.
pub(super) struct PendingBranch<'a> {
    /// Matcher to evaluate on demand.
    pub(super) pending: PendingMatcher<'a>,
    /// Matcher result before deferred evaluation.
    pub(super) initial: MatcherFileState,
}

/// Branch result and its projection's distinctness requirement.
pub(super) struct ResolvedBranch {
    /// Outcome after resolving pending matches.
    pub(super) state: MatcherFileState,
    /// Whether projection can emit duplicates.
    pub(super) dedup: PrefixDedup,
}

/// One branch's projection and the positions consumed by its tuples.
pub(super) struct BranchHits<'a> {
    /// Column mapping, validation rules and register stride.
    pub(super) spec: WriteSpec<'a>,
    /// Packed positions for this branch only.
    pub(super) tuples: Cow<'a, [Position]>,
}

/// Bundled context for materializing one `MatcherPlan::Union` node.
#[derive(Debug)]
pub struct UnionMaterialize<'a> {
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

/// Resolved per-branch states and deduplication requirement for a union node.
#[derive(Debug)]
pub(super) struct ResolvedUnion {
    /// Resolved state for each branch in `branches` order.
    pub states: Vec<MatcherFileState>,
    /// Number of non-empty branches.
    pub non_empty_count: Count,
    /// Deduplication requirement of the sole non-empty branch when `non_empty_count == 1`.
    pub single_dedup: PrefixDedup,
}

/// Only the active alternatives and settled branch states are needed for prescreening.
#[derive(Debug)]
pub struct UnionState<'a> {
    /// Epoch shared by live branches.
    pub file_epoch: PrefixEpoch,
    /// Settled and pending outcomes.
    pub states: &'a mut [MatcherFileState],
    /// Union queue consumed by this pass.
    pub union_active: &'a mut Vec<PrefixMatcherId>,
}
impl<'a> From<&'a mut PrefixScratch> for UnionState<'a> {
    fn from(file: &'a mut PrefixScratch) -> Self {
        Self {
            file_epoch: file.file_epoch,
            states: &mut file.states,
            union_active: &mut file.union_active,
        }
    }
}
