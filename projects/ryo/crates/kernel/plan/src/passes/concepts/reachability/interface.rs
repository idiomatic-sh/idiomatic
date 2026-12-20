//! Analyze row multiplicity and semijoin candidates.
use super::types::{
    JoinTestPolicy, KeptSource, MultiplicityView, ProbePatches, RowBehavior, Worked,
};
use crate::expansion::types::Steps;
use crate::lower::types::SchemaResolution;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_operators::steps::types::SourceOrdinal;
use ryo_operators::steps::types::StepNumber;
/// Analyze row multiplicity and semijoin candidates.
pub trait ReachabilityServicePort: Send + Sync {
    /// Return the probed (non-kept) source ordinal of a two-source select.
    fn probed_source(&self, kept: KeptSource) -> SourceOrdinal;
    /// Classify whether `step` passes each row of its `from` input through independently.
    fn row_behavior(&self, step: &OperatorCall) -> RowBehavior;
    /// Classify whether no consumer of `step` can observe duplicate rows.
    fn multiplicity_view(
        &self,
        steps: &Steps,
        memo: &mut [Worked],
        step: StepNumber,
    ) -> MultiplicityView;
    /// Return the kept source side of a two-source semijoin candidate.
    fn kept_source(
        &self,
        select: &SelectArguments,
        policy: JoinTestPolicy,
    ) -> SchemaResolution<KeptSource>;
    /// Follow readers once per pack and return only eligible probe sides.
    fn find_probes(&self, steps: &Steps) -> ProbePatches;
}
