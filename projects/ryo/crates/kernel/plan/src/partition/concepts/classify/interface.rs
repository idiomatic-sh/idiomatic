//! Per-operator locality classification for steps whose inputs are already classified.

use crate::expansion::types::Steps;
use crate::partition::concepts::anchors::types::AnchorMode;
use crate::partition::concepts::classify::types::LocalClassCandidate;
use crate::partition::concepts::columns::types::{StepLocalities, StepSet};
use ryo_relations::catalog::types::Relation;

/// Per-operator locality classification for steps whose inputs are already classified.
pub trait ClassifyServicePort: Send + Sync {
    /// Classify every step in topological order as [`Locality::Local`] or [`Locality::Wide`].
    fn classify(
        &self,
        steps: &Steps,
        mode: AnchorMode,
        sliced_held: &[Relation],
        excluded: &StepSet,
        local_class: LocalClassCandidate,
    ) -> StepLocalities;
}
