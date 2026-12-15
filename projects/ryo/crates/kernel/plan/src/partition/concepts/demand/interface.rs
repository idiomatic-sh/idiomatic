//! Crossing demand proofs: join domains, walk domains, ancestor domains, and reach bounds.

use crate::expansion::types::Steps;
use crate::partition::concepts::columns::types::{Locality, StepReach};
use crate::partition::concepts::demand::types::KeyedDemand;
use crate::partition::types::NodeDemand;
use ryo_operators::{RuleOrdinal, StepNumber};
use std::collections::{BTreeMap, BTreeSet};

/// Crossing demand proofs: join domains, walk domains, ancestor domains, and reach bounds.
pub(crate) trait DemandServicePort: Send + Sync {
    /// Prove keyed node domains for crossing inputs read by cross-file selects and/or native hierarchy axes.
    fn collect_keyed_domains(
        &self,
        steps: &Steps,
        rule: RuleOrdinal,
        local: &[Locality],
        reached: &[StepReach],
        inputs: &BTreeSet<StepNumber>,
    ) -> BTreeMap<StepNumber, KeyedDemand>;
    /// Prove `Reachable` node bounds for sources read only as `from` or `domain` of native hierarchy axes.
    fn collect_reach_domains(
        &self,
        steps: &Steps,
        rule: RuleOrdinal,
        local: &[Locality],
        reached: &[StepReach],
        inputs: &BTreeSet<StepNumber>,
    ) -> BTreeMap<StepNumber, NodeDemand>;
}
