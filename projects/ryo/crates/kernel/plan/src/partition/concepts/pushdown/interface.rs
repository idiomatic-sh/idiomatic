//! Cut-boundary single-source selection pushdown from `Wide` multi-source selects into `Local` filters.

use crate::expansion::types::RuleEmit;
use crate::expansion::types::Steps;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_tree::tree_read::types::Presence;

/// Cut-boundary single-source selection pushdown from `Wide` multi-source selects into `Local` filters.
pub trait PushdownServicePort: Send + Sync {
    /// Push total single-source conjuncts from `Wide` multi-source selects into `Local` child selects.
    ///
    /// Every pushed select projects all columns of its source so its output width equals its input
    /// width, guaranteeing `Multiplicity::All` unconditionally even if a worker binding overrides a
    /// catalog base with a supplied relation. Cross-file column trimming is still performed downstream
    /// by `crossing_columns`.
    fn pushdown_cut_filters(
        &self,
        steps: &mut Steps,
        rule: RuleOrdinal,
        rule_emit: &mut RuleEmit,
    ) -> Presence;
}
