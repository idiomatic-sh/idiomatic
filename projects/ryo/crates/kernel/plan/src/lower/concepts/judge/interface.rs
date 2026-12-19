//! Judge operations for the selected lowering graph.
use crate::lower::concepts::judge::types::JudgePack;
use ryo_ryoql::check::types::CheckedQuery;

/// Build the synthetic single-rule pack and declared shapes used when lowering a standalone checked query.
pub trait JudgeServicePort {
    /// Build the synthetic single-rule pack and declared shapes used when lowering a standalone checked query.
    fn build_judge_pack(&self, query: &CheckedQuery) -> JudgePack;
}
