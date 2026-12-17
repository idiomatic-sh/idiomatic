//! Crossing demand proofs: join domains, walk domains, ancestor domains, and reach bounds.

use crate::expansion::types::Steps;
use crate::partition::concepts::columns::types::Locality;
use crate::partition::concepts::columns::types::StepReach;
use crate::partition::concepts::partition_demand::types::KeyedDemand;
use crate::partition::types::NodeDemand;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::steps::types::StepNumber;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

/// Crossing demand proofs: join domains, walk domains, ancestor domains, and reach bounds.
pub trait PartitionDemandServicePort: Send + Sync {
    /// Prove `BelowAncestorDomain` for native child edges read only by ancestor axes sharing one local domain.
    fn collect_ancestor_domains(
        &self,
        steps: &Steps,
        rule: RuleOrdinal,
        local: &[Locality],
        reached: &[StepReach],
        inputs: &BTreeSet<StepNumber>,
    ) -> BTreeMap<StepNumber, StepNumber>;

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
