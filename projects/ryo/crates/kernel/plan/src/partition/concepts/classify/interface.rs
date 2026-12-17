//! Per-operator locality classification for steps whose inputs are already classified.

use crate::expansion::types::Steps;
use crate::partition::concepts::anchors::types::AnchorMode;
use crate::partition::concepts::classify::types::LocalClassCandidate;
use crate::partition::concepts::columns::types::Locality;
use ryo_operators::steps::types::StepNumber;
use ryo_relations::catalog::types::Relation;
use std::collections::BTreeSet;

/// Per-operator locality classification for steps whose inputs are already classified.
pub trait ClassifyServicePort: Send + Sync {
    /// Classify every step in topological order as [`Locality::Local`] or [`Locality::Wide`].
    fn classify(
        &self,
        steps: &Steps,
        mode: AnchorMode,
        sliced_held: &[Relation],
        excluded: &BTreeSet<StepNumber>,
        local_class: LocalClassCandidate,
    ) -> Vec<Locality>;
}
