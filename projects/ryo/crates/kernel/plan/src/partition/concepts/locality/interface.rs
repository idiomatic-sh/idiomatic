//! Fixed-point step locality classification and file-hosted reader binding checks.

use super::types::OrdinaryScopes;
use crate::expansion::types::Steps;
use crate::partition::concepts::anchors::types::AnchorMode;
use crate::partition::concepts::columns::types::StepLocalities;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_relations::catalog::types::Relation;

/// Fixed-point step locality classification and file-hosted reader binding checks.
pub trait LocalityServicePort: Send + Sync {
    /// Solve the fixed point for ordinary execution before testing file slices.
    fn classify_scopes(&self, steps: &Steps, rule: RuleOrdinal) -> OrdinaryScopes;
    /// Fixed-point locality classification rejecting file-hosted tables whose readers do not bind `File`.
    fn compute_local_steps(
        &self,
        steps: &Steps,
        rule: RuleOrdinal,
        mode: AnchorMode,
        sliced_held: &[Relation],
    ) -> StepLocalities;
}
