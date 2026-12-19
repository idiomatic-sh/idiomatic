//! Rule cut construction and crossing assembly.

use crate::expansion::types::Steps;
use crate::partition::concepts::columns::types::Locality;
use crate::partition::types::RuleCut;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::StepScope;

/// Rule cut construction and crossing assembly.
pub trait CrossingsServicePort: Send + Sync {
    /// Compute `RuleCut::{FileLocal, ProjectOnly, Split}` and all crossings for one rule.
    fn compute_rule_cut(
        &self,
        steps: &Steps,
        rule: RuleOrdinal,
        local: &[Locality],
        scopes: &[StepScope],
    ) -> RuleCut;
}
