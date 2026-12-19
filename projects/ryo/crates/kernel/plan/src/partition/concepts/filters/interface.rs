//! Crossing column projection and literal-key filter extraction across cross-file readers.

use super::types::CrossingProjection;
use crate::expansion::types::Steps;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::steps::types::StepNumber;

/// Crossing column projection and literal-key filter extraction across cross-file readers.
pub trait FiltersServicePort: Send + Sync {
    /// Inspect the same set of cross-file consumers for projection and literal filters.
    fn project_crossing(
        &self,
        steps: &Steps,
        rule: RuleOrdinal,
        source: StepNumber,
        readers: &[StepNumber],
    ) -> CrossingProjection;
}
